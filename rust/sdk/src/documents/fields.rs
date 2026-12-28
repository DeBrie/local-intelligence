//! Deterministic field extraction over the pages approved for this request.
//! Every supported value is a literal substring of a cited line.
use super::{error, json, Result, Value};
use std::collections::HashMap;

pub(super) struct Query<'a> {
    labels: Vec<&'a str>,
    index: HashMap<String, usize>,
}

#[derive(Default)]
struct Matches<'a> {
    first: Option<&'a str>,
    citations: Vec<Value>,
    redacted: bool,
}

// Keep the literal label and quote for display. Only the lookup key
// tolerates spacing introduced by layout engines or OCR.
fn label_key(label: &str) -> String {
    label
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

impl<'a> Query<'a> {
    pub(super) fn new(fields: &'a Value) -> Result<Self> {
        let invalid = || error("Expected 1-64 distinct field labels of at most 128 bytes each");
        let list = fields
            .as_array()
            .filter(|v| (1..=64).contains(&v.len()))
            .ok_or_else(invalid)?;
        let mut labels = Vec::new();
        let mut index = HashMap::new();
        for field in list {
            let label = field
                .as_str()
                .filter(|s| {
                    !s.is_empty()
                        && s.len() <= 128
                        && s.trim() == *s
                        && !s.contains([':', '=', '：', '＝'])
                        && !s.contains(char::is_control)
                })
                .ok_or_else(invalid)?;
            if index.insert(label_key(label), labels.len()).is_some() {
                return Err(invalid());
            }
            labels.push(label);
        }
        Ok(Self { labels, index })
    }

    pub(super) fn run(self, pages: &[String], redactions: usize) -> Value {
        let mut matches: Vec<_> = self.labels.iter().map(|_| Matches::default()).collect();
        for (page, text) in pages.iter().enumerate() {
            let mut offset = 0;
            for line in text.split_inclusive(['\r', '\n']) {
                let base = offset;
                offset += line.encode_utf16().count();
                let quote = line.trim();
                let Some((label, raw)) = quote.split_once([':', '=', '：', '＝']) else {
                    continue;
                };
                let Some(&i) = self.index.get(&label_key(label)) else {
                    continue;
                };
                let hit = &mut matches[i];
                let value = raw.trim();
                // Never let an unmasked duplicate override a withheld value.
                hit.redacted |= crate::retrieval::contains_mask(value);
                if hit.redacted
                    || value.is_empty()
                    || hit.first == Some(value)
                    || hit.citations.len() == 2
                {
                    continue;
                }
                hit.first.get_or_insert(value);
                let indent = line.len() - line.trim_start().len();
                let start = base + line[..indent].encode_utf16().count();
                hit.citations.push(json!({
                    "page":page+1, "quote":quote, "startIndex":start,
                    "endIndex":start+quote.encode_utf16().count()
                }));
            }
        }
        let fields: Vec<_> = self
            .labels
            .into_iter()
            .zip(matches)
            .map(|(label, mut hit)| {
                let (status, value) = if hit.redacted {
                    hit.citations.clear();
                    ("redacted", None)
                } else if hit.citations.len() > 1 {
                    ("ambiguous", None)
                } else if hit.first.is_none() {
                    ("missing", None)
                } else {
                    ("found", hit.first)
                };
                json!({"label":label,"status":status,"value":value,"citations":hit.citations})
            })
            .collect();
        json!({"fields":fields,"redactions":redactions})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn send(request: Value) -> Value {
        serde_json::from_str(&crate::execute(request.to_string()).unwrap()).unwrap()
    }

    #[test]
    fn exact_quotes_use_page_relative_utf16_with_unicode_and_crlf() {
        let page = "🌱 Invoice\r\n   Total: £45 🚲  \r\nDue Date = 30 June\nsubtotal: 20\nRef:";
        let result = send(
            json!({"op":"document.fields", "fields":["Total","Due date","Ref","Tax"],
            "reviewedPages":["", page, "total: £45 🚲\nDue date: 1 July"]}),
        );
        assert_eq!(result["redactions"], 0);
        let fields = &result["fields"];
        assert_eq!(fields[0]["value"], "£45 🚲");
        assert_eq!(fields[0]["status"], "found");
        assert_eq!(fields[0]["citations"].as_array().unwrap().len(), 1);
        assert_eq!(fields[1]["status"], "ambiguous");
        assert!(fields[1]["value"].is_null());
        assert_eq!(fields[1]["citations"][1]["page"], 3);
        for field in [&fields[0], &fields[1]] {
            let citation = &field["citations"][0];
            assert_eq!(citation["page"], 2);
            let start = citation["startIndex"].as_u64().unwrap() as usize;
            let end = citation["endIndex"].as_u64().unwrap() as usize;
            let units: Vec<_> = page.encode_utf16().collect();
            assert_eq!(
                String::from_utf16(&units[start..end]).unwrap(),
                citation["quote"]
            );
        }
        for i in [2, 3] {
            assert_eq!(fields[i]["status"], "missing");
            assert!(fields[i]["value"].is_null());
            assert_eq!(fields[i]["citations"], json!([]));
        }
    }

    #[test]
    fn duplicate_mask_markers_and_layout_spacing_do_not_expose_fields() {
        for marker in [
            "[RE DACTED]",
            "[Masked]",
            "***",
            "［hidden］",
            "[redac\u{200b}ted]",
        ] {
            let page = format!("🌎\r\n  Box\u{a0}  size： medium\r\nCase ID: hidden value\nCase\tID ＝  {marker}123");
            let result = send(
                json!({"op":"document.fields", "fields":["Box size", "Case ID"],
                "reviewedPages":[page]}),
            );
            let fields = &result["fields"];
            assert_eq!(fields[0]["value"], "medium");
            assert_eq!(
                fields[0]["citations"][0]["quote"],
                "Box\u{a0}  size： medium"
            );
            assert_eq!(fields[0]["citations"][0]["startIndex"], 6);
            assert_eq!(
                fields[1],
                json!({"label":"Case ID","value":null,"status":"redacted","citations":[]})
            );
            assert!(!result.to_string().contains("hidden value"));
        }
    }

    #[test]
    fn file_and_reviewed_inputs_withhold_redacted_values() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.txt");
        let text = "Ref: private\nRef: [REDACTED]\x0cFee: 25";
        std::fs::write(&path, text).unwrap();
        let file = send(
            json!({"op":"document.fields","filePath":path,"redactPII":false,"fields":["Ref","Fee"]}),
        );
        let reviewed = send(
            json!({"op":"document.fields","reviewedPages":text.split('\x0c').collect::<Vec<_>>(),"fields":["Ref","Fee"]}),
        );
        assert_eq!(file, reviewed);
        assert_eq!(
            file["fields"][0],
            json!({"label":"Ref","status":"redacted","value":null,"citations":[]})
        );
        assert_eq!(file["fields"][1]["citations"][0]["page"], 2);
        assert!(!file.to_string().contains("private"));
    }

    #[test]
    #[ignore = "requires dist/benchmarks and ONNX Runtime"]
    fn fields_use_only_the_masked_page() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/benchmarks");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.txt");
        std::fs::write(&path, "Case ID: WX-21 MA\nFee: fifteen").unwrap();
        let result = send(
            json!({"op":"document.fields", "filePath":path, "redactPII":true,
            "modelRoot":root, "redactFields":["Case ID"], "fields":["Case ID","Fee"]}),
        );
        assert_eq!(result["fields"][0]["status"], "redacted");
        assert!(!result.to_string().contains("WX-21"));
        assert_eq!(
            result["fields"][1]["citations"][0]["startIndex"],
            "Case ID: [REDACTED]\n".len()
        );
    }

    #[test]
    fn bad_fields_and_conflicting_options_are_rejected() {
        let request =
            json!({"op":"document.fields","reviewedPages":["Ref: hidden"],"fields":["Ref"]});
        for invalid in [
            json!([]),
            json!(null),
            json!([true]),
            json!([""]),
            json!(["x".repeat(129)]),
            json!(["Ref", "ref"]),
            json!(["Ref ID", "Ref  ID"]),
            json!(["Ref："]),
            json!(["hidden\nx"]),
            json!(["x:"]),
            json!(vec!["x"; 65]),
        ] {
            let mut bad = request.clone();
            bad["fields"] = invalid;
            let err = crate::execute(bad.to_string()).unwrap_err().to_string();
            assert!(!err.contains("hidden"));
        }
        for key in [
            "filePath",
            "redactFields",
            "redactPII",
            "modelRoot",
            "databasePath",
            "id",
            "hybrid",
        ] {
            let mut bad = request.clone();
            bad[key] = json!("hidden");
            assert!(crate::execute(bad.to_string()).is_err());
        }
    }
}
