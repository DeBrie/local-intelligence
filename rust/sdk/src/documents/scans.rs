//! Preserve the PDF's page order across native text and in-memory OCR.
use super::{error, field, models, session_options, Result, PAGE_LIMIT, STREAM_LIMIT, TEXT_LIMIT};
use hayro::hayro_syntax::Pdf;
use image::{ImageFormat, ImageReader, RgbImage};
use lopdf::{Document, Object, ObjectId};
use serde_json::Value;
use std::{cell::LazyCell, io::Cursor, path::Path};

#[used]
static PDF_FONT_NOTICES: &[u8] = include_bytes!("../../PDF-FONT-NOTICES.txt");

pub(super) fn pdf(bytes: &[u8], v: &Value, grids: &mut super::Grids) -> Result<Vec<String>> {
    let always = match v.get("pdfOcr") {
        None => false,
        Some(mode) if mode == "auto" => false,
        Some(mode) if mode == "always" => true,
        _ => return Err(error("Expected pdfOcr to be auto or always")),
    };
    let options = lopdf::LoadOptions::with_max_decompressed_size(STREAM_LIMIT);
    let doc =
        Document::load_mem_with_options(bytes, options).map_err(|_| error("Cannot read PDF"))?;
    if doc.is_encrypted() {
        return Err(error("Expected an unencrypted PDF"));
    }
    let count = doc
        .catalog()
        .and_then(|root| root.get_deref(b"Pages", &doc)?.as_dict())
        .and_then(|tree| tree.get_deref(b"Count", &doc)?.as_i64())
        .map_err(|_| error("Missing PDF page count"))?;
    let pages = doc.get_pages();
    if pages.is_empty() || pages.len() > PAGE_LIMIT || count != pages.len() as i64 {
        return Err(error("Expected a PDF with 1..=256 complete pages"));
    }
    let renderer = LazyCell::new(|| open(&doc, bytes, pages.len()));
    let mut size = 0;
    let mut output = Vec::with_capacity(pages.len());
    for (&number, &id) in &pages {
        let mut text = if always {
            String::new()
        } else {
            doc.extract_text_with_limit(&[number], STREAM_LIMIT)
                .map_err(|_| error(format!("Could not decode PDF page {number}")))?
        };
        if text.trim().is_empty() {
            let root = field(v, "modelRoot")
                .map_err(|_| error(format!("PDF page {number} needs modelRoot with PP-OCRv4")))?;
            let dir = Path::new(root).join(
                models::default_directory("ocr")
                    .ok_or_else(|| error("Missing default OCR model"))?,
            );
            // Bound combined page content even when bypassing native extraction.
            check_content(
                &doc.get_page_content_with_limit(id, STREAM_LIMIT)
                    .map_err(|_| error(format!("Cannot decode PDF page {number}")))?,
            )?;
            let image = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                rasterize(renderer.as_ref().map_err(error)?, number, id)
            }))
            .map_err(|_| error(format!("Could not render PDF page {number}")))?
            .map_err(|e| error(format!("PDF page {number}: {e}")))?;
            let _guard = models::inference_guard("ocr")?;
            let mut result = crate::vision::recognize_page(
                &dir,
                &image,
                session_options(v)?,
                v["reconstructTables"] == true,
            )
            .map_err(|e| error(format!("OCR failed on PDF page {number}: {e}")))?;
            super::capture_grid(grids, output.len(), &mut result);
            text = field(&result, "text")
                .map_err(|_| error(format!("OCR found no text on PDF page {number}")))?
                .to_owned();
        }
        size += text.len();
        if size > TEXT_LIMIT {
            return Err(error("Document text exceeds 2 MiB"));
        }
        output.push(text);
    }
    Ok(output)
}

// Inline images bypass the image XObject limits. Reject them before rendering.
fn check_content(content: &[u8]) -> Result<()> {
    if content.windows(2).any(|s| s == b"BI") {
        let ops = lopdf::content::Content::decode(content)
            .map_err(|_| error("Invalid PDF drawing commands"))?;
        if ops.operations.iter().any(|op| op.operator == "BI") {
            return Err(error("Inline PDF images are unsupported for OCR"));
        }
    }
    Ok(())
}

// The renderer has its own decoder. Check stream and source image budgets
// before handing it the document, including images referenced by form XObjects.
fn open(doc: &Document, bytes: &[u8], count: usize) -> Result<Pdf> {
    std::hint::black_box(PDF_FONT_NOTICES);
    let mut image_pixels = 0u64;
    let mut decoded = 0usize;
    for stream in doc.objects.values().filter_map(|obj| obj.as_stream().ok()) {
        let dict = &stream.dict;
        let filters = if dict.has(b"Filter") {
            stream.filters().map_err(|_| error("Invalid PDF filter"))?
        } else {
            Vec::new()
        };
        let subtype = dict
            .get_deref(b"Subtype", doc)
            .and_then(Object::as_name)
            .ok();
        if subtype == Some(b"Image") {
            let dimension = |key| {
                dict.get_deref(key, doc)
                    .and_then(Object::as_i64)
                    .ok()
                    .filter(|n| (1..=8192).contains(n))
                    .map(|n| n as u32)
                    .ok_or_else(|| error("Invalid PDF image dimensions"))
            };
            let (w, h) = (dimension(b"Width")?, dimension(b"Height")?);
            let pixels = u64::from(w) * u64::from(h);
            image_pixels += pixels;
            if pixels > 24_000_000 || image_pixels > 128_000_000 {
                return Err(error("PDF exceeds image pixel budget"));
            }
            if filters == [b"CCITTFaxDecode".as_slice()] {
                // Fax decoding allocates by Columns rather than Width.
                let columns = if dict.has(b"DecodeParms") {
                    let params = dict
                        .get_deref(b"DecodeParms", doc)
                        .and_then(Object::as_dict)
                        .map_err(|_| error("Invalid PDF fax parameters"))?;
                    params
                        .get_deref(b"Columns", doc)
                        .and_then(Object::as_i64)
                        .unwrap_or(1728)
                } else {
                    1728
                };
                if columns != i64::from(w) {
                    return Err(error("Inconsistent PDF fax dimensions"));
                }
                continue;
            }
            if filters.last().is_some_and(|&f| f == b"DCTDecode") {
                // Some producers ASCII-wrap JPEGs. Validate the actual JPEG
                // header, not just the dimensions declared in the PDF.
                let data;
                let jpeg = match filters.as_slice() {
                    [_] => stream.content.as_slice(),
                    [encoding, _] if matches!(*encoding, b"ASCII85Decode" | b"ASCIIHexDecode") => {
                        let mut wrapped = stream.clone();
                        wrapped.dict.set("Filter", Object::Name(encoding.to_vec()));
                        data = wrapped
                            .get_plain_content_with_limit(STREAM_LIMIT)
                            .map_err(|_| error("Unsupported or oversized wrapped JPEG"))?;
                        data.as_slice()
                    }
                    _ => return Err(error("Unsupported PDF JPEG filter chain")),
                };
                let dimensions = ImageReader::with_format(Cursor::new(jpeg), ImageFormat::Jpeg)
                    .into_dimensions()
                    .map_err(|_| error("Invalid PDF JPEG"))?;
                if dimensions != (w, h) {
                    return Err(error("Inconsistent PDF JPEG dimensions"));
                }
                continue;
            }
        }
        let plain = stream
            .get_plain_content_with_limit(STREAM_LIMIT)
            .map_err(|_| error("Unsupported or oversized PDF stream"))?;
        if subtype == Some(b"Form") || dict.has(b"PatternType") {
            check_content(&plain)?;
        }
        decoded += plain.len();
        if decoded > 128 * 1024 * 1024 {
            return Err(error("PDF exceeds decoded stream budget"));
        }
    }
    let pdf = Pdf::new(bytes.to_vec()).map_err(|_| error("Cannot open PDF for OCR"))?;
    if pdf.pages().len() != count {
        return Err(error("Inconsistent PDF page count"));
    }
    Ok(pdf)
}

fn rasterize(pdf: &Pdf, number: u32, id: ObjectId) -> Result<RgbImage> {
    let page = pdf
        .pages()
        .get((number - 1) as usize)
        .filter(|page| {
            page.raw()
                .obj_id()
                .is_some_and(|obj| obj.obj_number == id.0 && obj.gen_number == i32::from(id.1))
        })
        .ok_or_else(|| error("Inconsistent PDF page order"))?;
    let (w, h) = page.render_dimensions();
    let scale = (1920.0 / w.max(h)).min(2.0);
    if ![w, h]
        .into_iter()
        .all(|d| (1.0..=14_400.0).contains(&d) && d * scale >= 1.0)
    {
        return Err(error("Invalid PDF page dimensions"));
    }
    // A fresh cache releases decoded images between pages.
    let pixmap = hayro::render(
        page,
        &hayro::RenderCache::new(),
        &Default::default(),
        &Default::default(),
        &hayro::PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: hayro::vello_cpu::color::palette::css::WHITE,
        },
    );
    let (width, height) = (u32::from(pixmap.width()), u32::from(pixmap.height()));
    let mut rgb = Vec::with_capacity((width * height * 3) as usize);
    for pixel in pixmap.data_as_u8_slice().chunks_exact(4) {
        rgb.extend_from_slice(&pixel[..3]);
    }
    RgbImage::from_raw(width, height, rgb).ok_or_else(|| error("Invalid rendered page"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;
    use lopdf::{dictionary, Stream};
    use serde_json::json;
    use std::{fs, path::PathBuf};

    fn mixed(image: RgbImage, jpeg: bool) -> Vec<u8> {
        let mut doc = Document::with_version("1.5");
        let parent = doc.new_object_id();
        let font =
            doc.add_object(dictionary! {"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>"Helvetica"});
        let mut dict = dictionary! {"Type"=>"XObject","Subtype"=>"Image",
        "Width"=>image.width(), "Height"=>image.height(), "ColorSpace"=>"DeviceRGB", "BitsPerComponent"=>8};
        let pixels = if jpeg {
            dict.set("Filter", "DCTDecode");
            let mut out = Cursor::new(Vec::new());
            image.write_to(&mut out, ImageFormat::Jpeg).unwrap();
            out.into_inner()
        } else {
            image.into_raw()
        };
        let mut scan = Stream::new(dict, pixels);
        scan.compress().unwrap();
        let scan = doc.add_object(scan);
        let mut kids = Vec::<Object>::new();
        for commands in [
            "BT /F1 28 Tf 40 170 Td (Cover page) Tj ET",
            "q 320 0 0 250 0 0 cm /Scan Do Q",
        ] {
            let stream = doc.add_object(Stream::new(dictionary! {}, commands.as_bytes().to_vec()));
            let page =
                doc.add_object(dictionary! {"Type"=>"Page","Parent"=>parent,"Contents"=>stream});
            kids.push(page.into());
        }
        doc.objects.insert(
            parent,
            dictionary! {"Type"=>"Pages","Kids"=>kids,"Count"=>2,
                "MediaBox"=>vec![0.into(),0.into(),320.into(),250.into()],
                "Resources"=>dictionary!{"Font"=>dictionary!{"F1"=>font},"XObject"=>dictionary!{"Scan"=>scan}}}
            .into(),
        );
        let root = doc.add_object(dictionary! {"Type"=>"Catalog","Pages"=>parent});
        doc.trailer.set("Root", root);
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();
        bytes
    }

    #[test]
    fn rasterizes_images_and_checks_page_identity() {
        for jpeg in [false, true] {
            let bytes = mixed(RgbImage::from_pixel(40, 30, Rgb([200, 30, 30])), jpeg);
            let doc = Document::load_mem(&bytes).unwrap();
            let renderer = open(&doc, &bytes, 2).unwrap();
            let pages = doc.get_pages();
            let image = rasterize(&renderer, 2, pages[&2]).unwrap();
            assert_eq!(image.dimensions(), (640, 500));
            assert!(image.get_pixel(250, 200).0[1] < 40);
            assert!(rasterize(&renderer, 2, pages[&1]).is_err());
        }
    }

    #[test]
    fn rejects_large_images_and_conflicting_or_missing_options_before_indexing() {
        assert!(check_content(b"q BI /W 1 /H 1 /CS /G /BPC 8 ID A EI Q").is_err());
        let bytes = mixed(RgbImage::new(8193, 10), false);
        let doc = Document::load_mem(&bytes).unwrap();
        assert!(open(&doc, &bytes, 2).is_err());
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("mixed.pdf");
        let db = d.path().join("db");
        fs::write(&file, mixed(RgbImage::new(20, 20), false)).unwrap();
        let mut input = json!({"op":"document.ingest","databasePath":db,"id":"mixed",
            "filePath":file,"redactPII":false,"pdfOcr":"auto"});
        assert!(crate::execute(input.to_string())
            .unwrap_err()
            .to_string()
            .contains("page 2 needs modelRoot"));
        input["pdfOcr"] = json!("always");
        assert!(crate::execute(input.to_string())
            .unwrap_err()
            .to_string()
            .contains("page 1 needs modelRoot"));
        for mode in [Value::Null, json!("sometimes"), json!(true)] {
            input["pdfOcr"] = mode;
            assert!(crate::execute(input.to_string())
                .unwrap_err()
                .to_string()
                .contains("pdfOcr"));
        }
        let plain = d.path().join("text.txt");
        fs::write(&plain, "Plain").unwrap();
        input["filePath"] = json!(plain);
        input["pdfOcr"] = json!("auto");
        assert!(crate::execute(input.to_string()).is_err());
        assert!(!db.exists());
    }

    #[test]
    #[ignore = "requires dist/parity/defaults, dist/parity/vision and ONNX Runtime"]
    fn real_mixed_pdf_ocr_and_page_citation() {
        let dist = std::env::var_os("LI_DOC_FIXTURES")
            .map(PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist"));
        let image = image::open(dist.join("parity/vision/sample.png"))
            .unwrap()
            .into_rgb8();
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("mixed.pdf");
        let db = d.path().join("db");
        fs::write(&file, mixed(image, true)).unwrap();
        let send = |v: Value| -> Value {
            serde_json::from_str(&crate::execute(v.to_string()).unwrap()).unwrap()
        };
        let root = dist.join("parity/defaults");
        let result = send(
            json!({"op":"document.ingest","databasePath":db,"id":"mixed",
            "filePath":file,"modelRoot":root,"redactPII":false}),
        );
        assert_eq!(result["pages"], 2);
        // A failed import for the same ID must leave both old pages searchable.
        let blank = d.path().join("blank.pdf");
        fs::write(
            &blank,
            mixed(RgbImage::from_pixel(100, 100, Rgb([255; 3])), false),
        )
        .unwrap();
        let failure = crate::execute(
            json!({"op":"document.ingest","databasePath":db,"id":"mixed",
            "filePath":blank,"modelRoot":root,"redactPII":false})
            .to_string(),
        )
        .unwrap_err();
        assert!(failure.to_string().contains("no text on PDF page 2"));
        for (question, page) in [("Cover", 1), ("quick", 2)] {
            let hit = send(json!({"op":"rag.retrieve","databasePath":db,"question":question}));
            assert_eq!(hit[0]["metadata"]["page"], page);
        }
        let forced = send(
            json!({"op":"document.extract","filePath":file,"modelRoot":root,
            "redactPII":false, "pdfOcr":"always"}),
        );
        for (index, word) in ["cover", "quick"].iter().enumerate() {
            assert!(forced["pages"][index]
                .as_str()
                .unwrap()
                .to_lowercase()
                .contains(word));
        }
    }
}
