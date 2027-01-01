//! Offline document import. Extraction and masking finish before opening an index.
//! Neither source paths nor arbitrary user metadata are copied into passages.
use crate::{error, models, retrieval::Rag, runtime, session_options, SdkError, SESSIONS};
use regex::Regex;
use serde_json::{json, Value};
use std::{
    fs::File,
    io::{Cursor, Read},
    path::Path,
    sync::LazyLock,
};

mod fields;
mod scans;
use scans::pdf;
mod privacy;
use crate::pii::Protection;

type Result<T> = std::result::Result<T, SdkError>;
const FILE_LIMIT: usize = 16 * 1024 * 1024;
const TEXT_LIMIT: usize = 2 * 1024 * 1024;
const PAGE_LIMIT: usize = 256;
const STREAM_LIMIT: usize = 8 * 1024 * 1024;

fn field<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    v[key]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| error(format!("Expected non-empty {key}")))
}

pub(super) fn execute(v: &Value) -> Result<Value> {
    let extract_only = v["op"] == "document.extract";
    let fields_only = v["op"] == "document.fields";
    let reviewed = v.get("reviewedPages").is_some();
    for key in v
        .as_object()
        .ok_or_else(|| error("Expected a document request"))?
        .keys()
    {
        let allowed = match key.as_str() {
            "op" | "acceleration" | "intraOpNumThreads" => true,
            "modelRoot" | "filePath" | "redactPII" | "redactTerms" | "redactFields"
            | "piiProtection" | "piiEntityModelPath" | "piiEntityMode" | "pdfOcr" => !reviewed,
            "reconstructTables" => extract_only && v[key].is_boolean(),
            "fields" => fields_only,
            "reviewedPages" => !extract_only,
            "databasePath" | "id" | "tableName" | "chunkSize" | "hybrid" => {
                !extract_only && !fields_only
            }
            _ => false,
        };
        if !allowed {
            return Err(error("Unexpected or conflicting document options"));
        }
    }

    let fields = fields_only
        .then(|| fields::Query::new(&v["fields"]))
        .transpose()?;
    let options = session_options(v)?;
    let mut redactions = 0;
    let pages = if reviewed {
        let pages = v["reviewedPages"]
            .as_array()
            .filter(|p| p.len() <= PAGE_LIMIT)
            .ok_or_else(|| error("Expected up to 256 reviewed pages"))?;
        let mut size = 0;
        pages
            .iter()
            .map(|page| {
                let text = page
                    .as_str()
                    .ok_or_else(|| error("Expected a string per page"))?;
                size += text.len();
                if size > TEXT_LIMIT {
                    return Err(error("Document text exceeds 2 MiB"));
                }
                Ok(text.to_owned())
            })
            .collect::<Result<Vec<_>>>()?
    } else {
        let redact = v["redactPII"]
            .as_bool()
            .ok_or_else(|| error("Set redactPII explicitly"))?;
        let protection = Protection::from_request(v)?;
        let mut grids = Vec::new();
        let mut pages = extract(v, &mut grids)?;
        check_pages(&pages)?;
        if redact {
            let root = Path::new(field(v, "modelRoot")?);
            let dir = runtime::model_directory(root, "bert-small-pii", "latest")
                .map_err(error)?
                .canonicalize()
                .map_err(error)?;
            let _guard = models::inference_guard("pii")?;
            redactions = SESSIONS
                .run_with_options(
                    &dir,
                    options,
                    runtime::onnx::Bert::load_with_options,
                    |bert| {
                        let mut count = 0;
                        for page in &mut pages {
                            let masked = mask(page, &protection, |text| bert.detect(text, 0.5))?;
                            *page = masked.0;
                            count += masked.1;
                        }
                        Ok(count)
                    },
                )
                .map_err(error)?;
        }
        // Apply geometry only after scanning the original line breaks for private fields.
        for (page, lines, tables) in grids {
            reconstruct(&mut pages[page], lines, &tables);
        }
        pages
    };
    check_pages(&pages)?;
    if extract_only {
        return Ok(json!({"pages":pages, "redactions":redactions}));
    }
    if let Some(fields) = fields {
        return Ok(fields.run(&pages, redactions));
    }

    let id = field(v, "id")?;
    let database = &v["databasePath"];
    if database == ":memory:" || id.len() > 512 {
        return Err(error(
            "Expected a persistent database and an id of at most 512 bytes",
        ));
    }
    let table = if v.get("tableName").is_some() {
        field(v, "tableName")?
    } else {
        "rag_index"
    };
    let chunk_size = match v.get("chunkSize") {
        Some(n) => n
            .as_u64()
            .filter(|n| (1..=65536).contains(n))
            .ok_or_else(|| error("Expected chunkSize in 1..=65536"))? as usize,
        None => 800,
    };
    // A very small chunkSize can turn a bounded input into millions of embeddings.
    if v.get("hybrid").is_some() && chunk_size < 64 {
        return Err(error("Hybrid document ingestion requires chunkSize >= 64"));
    }
    let mut rag = Rag::open_location(database, table).map_err(error)?;
    let chunks = crate::hybrid::index_pages(&mut rag, v, id, &pages, chunk_size)?;
    Ok(json!({"id":id, "pages":pages.len(), "chunks":chunks, "redactions":redactions}))
}

fn check_pages(pages: &[String]) -> Result<()> {
    if pages.is_empty() || pages.len() > PAGE_LIMIT || pages.iter().all(|p| p.trim().is_empty()) {
        return Err(error("Expected 1..=256 pages with extractable text"));
    }
    if pages.iter().any(|p| p.contains('\0'))
        || pages.iter().map(String::len).sum::<usize>() > TEXT_LIMIT
    {
        return Err(error(
            "Expected at most 2 MiB of text without NUL characters",
        ));
    }
    Ok(())
}

fn read_limited(input: impl Read, limit: usize) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    input
        .take(limit as u64 + 1)
        .read_to_end(&mut out)
        .map_err(error)?;
    if out.len() > limit {
        return Err(error("Document exceeds size limit"));
    }
    Ok(out)
}

// Retain only line indices and counts, never a second copy of the OCR text.
type Grids = Vec<(usize, usize, Value)>;

fn capture_grid(grids: &mut Grids, page: usize, result: &mut Value) {
    if let (Some(lines), Some(_)) = (result["lines"].as_array(), result["tables"].as_array()) {
        grids.push((page, lines.len(), result["tables"].take()));
    }
}

fn reconstruct(page: &mut String, count: usize, tables: &Value) {
    // A multi-line mask invalidates the indices. Never infer a new position.
    let mut lines: Vec<_> = page.split('\n').collect();
    if lines.len() != count {
        return;
    }
    let mut joins = vec![false; count];
    for table in tables.as_array().into_iter().flatten() {
        let Ok(rows) = serde_json::from_value::<Vec<Vec<usize>>>(table["rows"].clone()) else {
            continue;
        };
        let cells: Vec<_> = rows.iter().flatten().copied().collect();
        let Some(&first) = cells.iter().min() else {
            continue;
        };
        let mut indices = cells.clone();
        indices.sort_unstable();
        // Reorder only a complete contiguous block. Keep surrounding prose in place.
        if first + indices.len() > count
            || !indices.iter().copied().eq(first..first + indices.len())
        {
            continue;
        }
        let ordered: Vec<_> = cells.iter().map(|&i| lines[i]).collect();
        lines[first..first + ordered.len()].copy_from_slice(&ordered);
        let mut offset = first;
        for row in rows {
            for i in 0..row.len() {
                joins[offset + i] = i > 0;
            }
            offset += row.len();
        }
    }
    let mut output = String::with_capacity(page.len());
    for (i, line) in lines.into_iter().enumerate() {
        if i > 0 {
            output.push(if joins[i] { '\t' } else { '\n' });
        }
        output.push_str(line);
    }
    *page = output;
}

fn extract(v: &Value, grids: &mut Grids) -> Result<Vec<String>> {
    let path = Path::new(field(v, "filePath")?);
    let meta = path.metadata().map_err(error)?;
    if !meta.is_file() || meta.len() > FILE_LIMIT as u64 {
        return Err(error("Expected a local document of at most 16 MiB"));
    }
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if ext != "pdf" && v.get("pdfOcr").is_some() {
        return Err(error("pdfOcr requires a PDF file"));
    }
    if matches!(ext.as_str(), "jpg" | "jpeg" | "png") {
        let mut request = json!({"op":"ocr", "imagePath":path, "modelRoot":field(v, "modelRoot")?});
        for key in ["acceleration", "intraOpNumThreads"] {
            if let Some(value) = v.get(key) {
                request[key] = value.clone();
            }
        }
        request["includeTables"] = json!(v["reconstructTables"] == true);
        let mut result: Value =
            serde_json::from_str(&crate::execute(request.to_string())?).map_err(error)?;
        capture_grid(grids, 0, &mut result);
        return Ok(vec![field(&result, "text")?.to_owned()]);
    }
    let file = File::open(path).map_err(error)?;
    match ext.as_str() {
        "pdf" => pdf(&read_limited(file, FILE_LIMIT)?, v, grids),
        "docx" => docx(&read_limited(file, FILE_LIMIT)?),
        "txt" | "md" | "html" | "htm" => {
            let bytes = read_limited(file, TEXT_LIMIT)?;
            let text = std::str::from_utf8(&bytes)
                .map_err(error)?
                .trim_start_matches('\u{feff}');
            if matches!(ext.as_str(), "html" | "htm") {
                if text.bytes().filter(|&b| b == b'<').count() > 100_000 {
                    return Err(error("HTML markup exceeds document budget"));
                }
                Ok(vec![html(text)])
            } else {
                Ok(text
                    .split('\x0c')
                    .take(PAGE_LIMIT + 1)
                    .map(str::to_owned)
                    .collect())
            }
        }
        _ => Err(error("Unsupported document extension")),
    }
}

// Read Word's main story only. Never unpack files or resolve relationships.
fn docx(bytes: &[u8]) -> Result<Vec<String>> {
    let mut archive =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| error("Invalid DOCX archive"))?;
    let xml = archive
        .by_name("word/document.xml")
        .map_err(|_| error("Missing DOCX body"))?;
    let bytes = read_limited(xml, STREAM_LIMIT)?;
    // roxmltree preallocates from markup counts before it enforces nodes_limit.
    if bytes.iter().filter(|&&b| b == b'<' || b == b'=').count() > 500_000 {
        return Err(error("DOCX markup exceeds document budget"));
    }
    let doc = roxmltree::Document::parse_with_options(
        std::str::from_utf8(&bytes).map_err(error)?,
        roxmltree::ParsingOptions {
            nodes_limit: 250_000,
            allow_dtd: false,
            ..Default::default()
        },
    )
    .map_err(|_| error("Invalid DOCX XML"))?;
    let mut pages = vec![String::new()];
    for node in doc.descendants().filter(|n| n.is_element()) {
        let current = pages.last_mut().unwrap();
        match node.tag_name().name() {
            "t" => current.push_str(node.text().unwrap_or_default()),
            "p" | "cr" => current.push('\n'),
            "tab" => current.push('\t'),
            "br" if node
                .attributes()
                .any(|a| a.name() == "type" && a.value() == "page") =>
            {
                if pages.len() == PAGE_LIMIT {
                    return Err(error("DOCX exceeds 256 pages"));
                }
                pages.push(String::new());
            }
            "br" => current.push('\n'),
            _ => (),
        }
    }
    Ok(pages)
}

fn html(text: &str) -> String {
    use ego_tree::iter::Edge;
    use scraper::Node;
    let doc = scraper::Html::parse_document(text);
    let mut out = String::new();
    let mut hidden = 0usize;
    for edge in doc.root_element().traverse() {
        let node = match edge {
            Edge::Open(n) | Edge::Close(n) => n,
        };
        match node.value() {
            Node::Element(el)
                if matches!(
                    el.name(),
                    "head" | "script" | "style" | "template" | "noscript"
                ) || el.attr("hidden").is_some() =>
            {
                if matches!(edge, Edge::Open(_)) {
                    hidden += 1;
                } else {
                    hidden -= 1;
                }
            }
            Node::Text(s) if hidden == 0 && matches!(edge, Edge::Open(_)) => {
                // Pretty-printed table markup often inserts blank lines between
                // a label and the adjoining cell. Preserve real spaces in cells.
                let layout = s.trim().is_empty()
                    && node.parent().is_some_and(|parent| {
                        matches!(parent.value(), Node::Element(el) if matches!(
                        el.name(), "tr" | "table" | "tbody" | "thead" | "tfoot"))
                    });
                if !layout {
                    out.push_str(s);
                }
            }
            Node::Element(el)
                if hidden == 0
                    && matches!(
                        el.name(),
                        "br" | "p"
                            | "div"
                            | "li"
                            | "td"
                            | "th"
                            | "h1"
                            | "h2"
                            | "h3"
                            | "h4"
                            | "h5"
                            | "h6"
                    )
                    && !out.ends_with('\n') =>
            {
                out.push('\n')
            }
            _ => (),
        }
    }
    out.trim().to_owned()
}

// Scan structured identifiers across the entire page, including BERT window boundaries.
// Keep email and number scans independent. A numeric range ending in the local
// part of an email must not hide that email from the next search.
static EMAIL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\w.%+-]+@[\w-]+(?:\.[\w-]+)+").unwrap());
// A single match covers adjacent phone, card and SSN groups. Limiting the
// number of separators or digits could leave a trailing fragment in cleartext.
static NUMBERS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\+?\d(?:[\p{Zs}\t().-]*\d){6,}").unwrap());

fn mask(
    page: &str,
    protection: &Protection,
    mut detect: impl FnMut(&str) -> std::result::Result<Vec<runtime::onnx::Entity>, runtime::Error>,
) -> std::result::Result<(String, usize), runtime::Error> {
    let dates = protection.contract_dates(page);
    let mut spans: Vec<_> = EMAIL
        .find_iter(page)
        .chain(
            NUMBERS
                .find_iter(page)
                .filter(|m| !dates.contains(m.start(), m.end())),
        )
        .map(|s| (s.start(), s.end()))
        .collect();

    privacy::mask_names(page, &mut spans);
    protection.scan_document_labels(page, &mut spans);
    protection.scan_model(page, |start, end, _, _| spans.push((start, end)));
    protection.scan(page, |start, end, _| spans.push((start, end)));

    // Small overlapping windows keep names and addresses visible across splits.
    // The strict model tokenizer also rejects any unexpected token overflow.
    let mut start = 0;
    while start < page.len() {
        let tail = &page[start..];
        let end = tail.char_indices().nth(448).map_or(tail.len(), |(i, _)| i);
        let window = &tail[..end];
        let offsets: Vec<_> = window
            .char_indices()
            .flat_map(|(i, c)| std::iter::repeat_n(start + i, c.len_utf16()))
            .chain(std::iter::once(start + end))
            .collect();
        for entity in detect(window)? {
            let from = offsets.get(entity.start_index as usize);
            let to = offsets.get(entity.end_index as usize);
            match (from, to) {
                (Some(&a), Some(&b)) if a < b => {
                    if !protection.retain_model_span(page, &dates, entity.kind, a, b) {
                        spans.push((a, b));
                    }
                }
                _ => return Err(runtime::Error::Invalid("Invalid document PII offsets")),
            }
        }
        if end == tail.len() {
            break;
        }
        start += window.char_indices().rev().nth(79).unwrap().0;
    }

    spans.sort_unstable();
    let mut masked = String::with_capacity(page.len());
    let mut cursor = 0;
    let mut count = 0;
    for (from, to) in spans {
        if from >= cursor {
            masked.push_str(&page[cursor..from]);
            masked.push_str("[REDACTED]");
            count += 1;
        }
        cursor = cursor.max(to);
    }
    masked.push_str(&page[cursor..]);
    Ok((masked, count))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io::Write, path::PathBuf};

    fn send(request: Value) -> Value {
        serde_json::from_str(&crate::execute(request.to_string()).unwrap()).unwrap()
    }

    #[test]
    fn encrypted_review_is_readable_only_with_the_matching_key() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("docs.li");
        let db = json!({"encryptedPath":path, "keyHex":"dc".repeat(32)});
        let mut ingest = json!({"op":"document.ingest","databasePath":db,"id":"doc",
            "reviewedPages":["Cover","The renewal fee is £450."]});
        assert_eq!(send(ingest.clone())["chunks"], 2);
        let bytes = fs::read(&path).unwrap();
        assert!(!bytes.windows(7).any(|s| s == b"renewal"));
        ingest["databasePath"]["keyHex"] = json!("01".repeat(32));
        assert!(crate::execute(ingest.to_string()).is_err());
        assert_eq!(bytes, fs::read(&path).unwrap());
        let answer = send(
            json!({"op":"rag.answer","databasePath":db,"question":"What is the renewal fee?","answerMode":"strict"}),
        );
        assert_eq!(answer["answer"], "[1] The renewal fee is £450.");
        assert_eq!(answer["sources"][0]["metadata"]["page"], 2);
    }

    #[test]
    fn reviewed_pages_keep_provenance_and_replace_the_whole_document() {
        let d = tempfile::tempdir().unwrap();
        let db = d.path().join("docs.sqlite");
        let text = d.path().join("raw-secret.txt");
        fs::write(
            &text,
            "front page\x0cPassenger Alice Example boards in Paris.",
        )
        .unwrap();
        let extracted = send(json!({"op":"document.extract","filePath":text,"redactPII":false}));
        assert_eq!(extracted["pages"][0], "front page");
        let query = json!({"op":"rag.retrieve", "databasePath":db, "question":"Paris"});
        let mut review = json!({"op":"document.ingest","databasePath":db, "id":"ref-1",
            "reviewedPages":["front page","Passenger [REDACTED] boards in Paris."]});
        assert_eq!(send(review.clone())["chunks"], 2);
        let hit = send(query.clone());
        assert_eq!(hit[0]["metadata"], json!({"page":2}));
        assert_eq!(hit[0]["id"], "ref-1");
        let stored = fs::read(&db).unwrap();
        for secret in ["Alice", "alice", "raw-secret"] {
            assert!(!stored.windows(secret.len()).any(|x| x == secret.as_bytes()));
        }
        let failed = json!({"op":"document.ingest","databasePath":db, "id":"ref-1",
            "filePath":text,"redactPII":true, "modelRoot":d.path()});
        assert!(crate::execute(failed.to_string()).is_err());
        assert_eq!(send(query.clone()), hit);
        review["reviewedPages"] = json!(["No scheduled trips"]);
        assert_eq!(send(review)["chunks"], 1);
        assert_eq!(send(query), json!([]));
    }

    #[test]
    fn fail_closed_on_bad_options_invalid_files_or_limits() {
        let d = tempfile::tempdir().unwrap();
        let db = d.path().join("docs.sqlite");
        let text = d.path().join("secret.txt");
        fs::write(&text, "sensitive").unwrap();
        for args in [
            json!({"filePath":text}),
            json!({"filePath":text,"redactPII":"true"}),
            json!({"filePath":text,"redactPII":true}),
            json!({"filePath":text,"redactPII":false,"reviewedPages":["unsafe"]}),
            json!({"reviewedPages":["unsafe"],"redactPII":true}),
            json!({"reviewedPages":["text"],"metadata":{"name":"Alice"}}),
            json!({"reviewedPages":vec!["one";257]}),
            json!({"reviewedPages":["  "]}),
        ] {
            let mut request = json!({"op":"document.ingest","databasePath":db,"id":"ref"});
            request
                .as_object_mut()
                .unwrap()
                .extend(args.as_object().unwrap().clone());
            assert!(crate::execute(request.to_string()).is_err());
            assert!(!db.exists());
        }
        assert!(read_limited(Cursor::new(b"1234"), 3).is_err());
        assert!(pdf(b"Not a PDF", &Value::Null, &mut vec![]).is_err());
        assert!(docx(b"Not a DOCX").is_err());
    }

    #[test]
    fn html_and_docx_keep_inline_runs_and_drop_markup() {
        let content = html("<head><title>Trash</title></head><body><p>Ticket &amp; <strong>fare</strong></p><p hidden>debug</p>Test<i>@</i>example.com<script>secret()</script></body>");
        assert_eq!(content, "Ticket & fare\nTest@example.com");
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file(
            "word/document.xml",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(br#"<w:document xmlns:w="urn:test"><w:body><w:p><w:r><w:t>Tom &amp; </w:t></w:r><w:r><w:t>Sam</w:t><w:br w:type="page"/><w:t>Second</w:t></w:r></w:p></w:body></w:document>"#).unwrap();
        assert_eq!(
            docx(&zip.finish().unwrap().into_inner()).unwrap(),
            ["\nTom & Sam", "Second"]
        );
    }

    #[test]
    fn tables_use_only_aligned_remaining_lines() {
        let tables = json!([{"rows":[[2,1],[3,4],[5,6]]}]);
        let mut page = "title\nprice\nitem\nfruit\n[REDACTED]\nbread\n5\nend".to_owned();
        let original = page.clone();
        reconstruct(&mut page, 9, &tables);
        assert_eq!(page, original);
        reconstruct(&mut page, 8, &tables);
        assert_eq!(page, "title\nitem\tprice\nfruit\t[REDACTED]\nbread\t5\nend");
    }

    #[test]
    fn pdf_keeps_pages_separate() {
        use lopdf::{dictionary, Document, Object, Stream};
        let mut doc = Document::with_version("1.5");
        let parent = doc.new_object_id();
        let font =
            doc.add_object(dictionary! {"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>"Courier"});
        let mut kids = Vec::<Object>::new();
        for text in ["First", "Second"] {
            let bytes = format!("BT /F1 14 Tf ({text}) Tj ET").into_bytes();
            let stream = doc.add_object(Stream::new(dictionary! {}, bytes));
            let page =
                doc.add_object(dictionary! {"Type"=>"Page","Parent"=>parent,"Contents"=>stream});
            kids.push(page.into());
        }
        doc.objects.insert(
            parent,
            dictionary! {"Type"=>"Pages","Kids"=>kids,"Count"=>2,
            "Resources"=>dictionary!{"Font"=>dictionary!{"F1"=>font}}}
            .into(),
        );
        let root = doc.add_object(dictionary! {"Type"=>"Catalog","Pages"=>parent});
        doc.trailer.set("Root", root);
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();
        let pages = pdf(&bytes, &Value::Null, &mut vec![]).unwrap();
        assert_eq!(
            pages.iter().map(|s| s.trim()).collect::<Vec<_>>(),
            ["First", "Second"]
        );
    }

    #[test]
    fn overlapping_structured_identifiers_never_leave_an_unmasked_tail() {
        for text in [
            "123-45-6789 5678-9876-1234-9876",
            "+44 1234 567890 0123456789@example.com",
            "0123\u{a0}456\u{a0}7890",
            "１２３４５６７８９０",
        ] {
            let (masked, _) = mask(text, &Protection::default(), |_| Ok(vec![])).unwrap();
            assert_eq!(masked, "[REDACTED]");
        }
    }

    #[test]
    fn masks_full_page_and_utf16_spans_even_across_window_boundaries() {
        let text = format!(
            "{} 🌱 Jane Smith jane@example.com  Call 555-123-4567 or SSN 123-45-6789.",
            "a".repeat(435)
        );
        let (output, count) = mask(&text, &Protection::default(), |s| {
            let mut found = vec![];
            for (i, name) in s.match_indices("Jane Smith") {
                let start_index = s[..i].encode_utf16().count() as i32;
                found.push(runtime::onnx::Entity {
                    kind: "person",
                    start_index,
                    end_index: start_index + name.len() as i32,
                    confidence: 1.0,
                });
            }
            Ok(found)
        })
        .unwrap();
        assert_eq!(count, 4);
        assert!(output.ends_with("🌱 [REDACTED] [REDACTED]  Call [REDACTED] or SSN [REDACTED]."));
        assert!(mask(&text, &Protection::default(), |_| Err(runtime::Error::Busy)).is_err());
    }

    #[cfg(feature = "language")]
    #[test]
    #[ignore = "requires dist/parity/language/minilm and ONNX Runtime"]
    fn hybrid_search_preserves_page_metadata() {
        let dist = std::env::var_os("LI_DOC_FIXTURES")
            .map(PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist"));
        let d = tempfile::tempdir().unwrap();
        let db = d.path().join("docs.sqlite");
        let engine = json!({"modelPath":dist.join("parity/language/minilm")});
        let input = json!({"op":"document.ingest","id":"policy","databasePath":db,
            "reviewedPages":["The ticket office closes at six.","Bicycles travel free on weekend trains."],
            "hybrid":engine});
        assert_eq!(send(input)["pages"], 2);
        let hit = send(
            json!({"op":"rag.retrieve","databasePath":db,"hybrid":engine,
            "question":"Can I bring my bike at no charge on Saturdays?"}),
        );
        assert_eq!(hit[0]["metadata"]["page"], 2);
        assert_eq!(hit[0]["id"], "policy");
    }

    #[test]
    #[ignore = "requires dist/benchmarks, dist/parity/defaults and ONNX Runtime"]
    fn real_ocr_and_pii() {
        let dist = std::env::var_os("LI_DOC_FIXTURES")
            .map(PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist"));
        let ocr = send(
            json!({"op":"document.extract", "filePath":dist.join("parity/vision/sample.png"),
            "modelRoot":dist.join("parity/defaults"), "redactPII":false}),
        );
        assert!(ocr["pages"][0]
            .as_str()
            .unwrap()
            .to_lowercase()
            .contains("quick"));
        let d = tempfile::tempdir().unwrap();
        let db = d.path().join("docs.sqlite");
        let file = d.path().join("private.txt");
        fs::write(
            &file,
            "🌱 My name is John Smith and I live in London.\nContact alice@example.com. Contact Alex at noon. Internal code zeta+616.",
        )
        .unwrap();
        let input = json!({"op":"document.ingest","id":"sample","databasePath":db,"filePath":file,
            "modelRoot":dist.join("benchmarks"),"redactPII":true, "redactTerms":["zeta+616"]});
        assert!(send(input)["redactions"].as_u64().unwrap() >= 2);
        let stored = fs::read(db).unwrap();
        for secret in [
            "John",
            "john",
            "Smith",
            "smith",
            "alice",
            "example.com",
            "Alex",
            "alex",
            "zeta",
        ] {
            assert!(!stored.windows(secret.len()).any(|x| x == secret.as_bytes()));
        }
    }
}
