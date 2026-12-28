//! Document-specific name labels augment the common text and document policy.
use super::{LazyLock, Regex};

// Restrict automatic matching to explicit introductions, salutations and
// contact labels. Using capitalization alone would erase most document headings.
static NAMES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?m)(?:(?i:\b(?:my name is|contact|dear|hello|hi|attn|attention|signed by|prepared by|patient|employee|recipient|(?:full |first |last |customer |patient )?name))",
        r"(?:[\p{Zs}\t]*[:=,][\p{Zs}\t]*|[\p{Zs}\t]+)",
        r"|(?i:\b(?:mr|mrs|ms|miss|dr|prof))\.?[\p{Zs}\t]+)",
        r"(?P<name>[\p{Lu}\p{Lt}][\p{L}\p{M}'’\-]*(?:[\p{Zs}\t]+[\p{Lu}\p{Lt}][\p{L}\p{M}'’\-]*){0,3})\b"
    )).unwrap()
});

pub(super) fn mask_names(page: &str, spans: &mut Vec<(usize, usize)>) {
    for captures in NAMES.captures_iter(page) {
        let name = captures.name("name").unwrap();
        spans.push((name.start(), name.end()));
    }
}

#[cfg(test)]
mod tests {
    use crate::pii::Protection;
    use serde_json::{json, Value};
    use std::{fs, path::Path};

    #[test]
    fn contract_dates_keep_context_across_overlapping_windows() {
        let policy = Protection::from_request(&json!({"op":"document.extract",
            "redactPII":true, "piiProtection":"contract"}))
        .unwrap();
        let text = format!(
            "{}Agreement expires on 2027-06-30. DOB: 1990-03-08.",
            " ".repeat(422)
        );
        let (masked, count) = super::super::mask(&text, &policy, |window| {
            Ok(window
                .match_indices("2027")
                .map(|(i, _)| crate::runtime::onnx::Entity {
                    kind: "date_time",
                    start_index: i as i32,
                    end_index: i as i32 + 4,
                    confidence: 1.0,
                })
                .collect())
        })
        .unwrap();
        assert_eq!(
            masked.trim_start(),
            "Agreement expires on 2027-06-30. DOB: [REDACTED]."
        );
        assert_eq!(count, 1);
        let (masked, _) =
            super::super::mask("Agreement expires on 2027-06-30-5678", &policy, |_| {
                Ok(vec![])
            })
            .unwrap();
        assert_eq!(masked, "Agreement expires on [REDACTED]");
    }

    #[test]
    #[ignore = "requires dist/benchmarks and ONNX Runtime"]
    fn real_contract_review_preserves_expiry_and_excludes_private_data() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/benchmarks");
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("agreement.txt");
        let db = dir.path().join("index.sqlite");
        let page = "The service agreement expires on 30 June 2027. The renewal fee is £450.";
        fs::write(
            &file,
            format!(
                "Contact Jane Smith at jane@example.com. DOB: 1990-04-03. ID Zeta+616.\u{c}{page}"
            ),
        )
        .unwrap();
        let send = |v: Value| -> Value {
            serde_json::from_str(&crate::execute(v.to_string()).unwrap()).unwrap()
        };
        let mut request = json!({"op":"document.extract","filePath":file,"modelRoot":root,
            "redactPII":true,"piiProtection":"contract","redactTerms":["Zeta+616"]});
        let preview = send(request.clone());
        assert_eq!(preview["pages"][1], page);
        assert!(!db.exists());
        assert_eq!(
            send(json!({"op":"pii.redact","text":page,"modelRoot":root,
            "piiProtection":"contract"}))["redactedText"],
            page
        );
        assert_eq!(
            send(json!({"op":"pii.redact","text":page,"modelRoot":root,
            "piiProtection":"contract","redactTerms":["30 June 2027"]}))["redactions"],
            1
        );
        request["op"] = json!("document.ingest");
        request["databasePath"] = json!(db);
        request["id"] = json!("opaque-42");
        assert_eq!(send(request)["redactions"], preview["redactions"]);
        let stored = fs::read(&db).unwrap();
        for secret in ["Jane", "Smith", "example.com", "1990", "Zeta"] {
            assert!(!preview.to_string().contains(secret));
            assert!(!stored.windows(secret.len()).any(|x| x == secret.as_bytes()));
        }
        let hit =
            send(json!({"op":"rag.retrieve","databasePath":db,"question":"agreement expires"}));
        assert_eq!(hit[0]["text"], page);
        assert_eq!(hit[0]["metadata"]["page"], 2);
    }

    #[test]
    fn protects_labeled_names_with_empty_detector() {
        for (text, expected) in [
            ("Contact Alex at noon.", "Contact [REDACTED] at noon."),
            ("Patient name: María O’Neill", "Patient name: [REDACTED]"),
            ("🌱 Hello Zoë!", "🌱 Hello [REDACTED]!"),
            ("Prepared by Jean-Luc Picard", "Prepared by [REDACTED]"),
            ("Contact us on Monday.", "Contact us on Monday."),
            ("London Bridge", "London Bridge"),
        ] {
            let result = super::super::mask(text, &Protection::default(), |_| Ok(vec![])).unwrap();
            assert_eq!(result.0, expected);
        }
    }

    #[test]
    fn handles_literal_unicode_terms_and_overlapping_secrets() {
        let rules = Protection::from_request(&json!({"op":"document.extract","redactPII":true,
            "redactTerms":["Éloïse Martin","A+B","aba","bab","Bob","Bobby","A."]}))
        .unwrap();
        let result = super::super::mask(
            "🌱 ÉLOÏSE\nMartin, a+b, ABABA, bobby, A. Ann",
            &rules,
            |_| Ok(vec![]),
        )
        .unwrap();
        assert_eq!(
            result,
            (
                "🌱 [REDACTED], [REDACTED], [REDACTED], [REDACTED], [REDACTED] Ann".into(),
                5
            )
        );
    }

    #[test]
    fn enhanced_rules_cover_identifiers_crossing_windows() {
        let rules = Protection::from_request(&json!({
            "op":"document.extract","redactPII":true,"piiProtection":"enhanced",
            "redactTerms":["private-value"]
        }))
        .unwrap();
        let prefix = " .".repeat(220);
        let text = format!(
            "{prefix} https://example.net/{}?code=private-value",
            "A".repeat(550)
        );
        let (output, count) = super::super::mask(&text, &rules, |_| Ok(vec![])).unwrap();
        assert_eq!(output, format!("{prefix} [REDACTED]"));
        assert_eq!(count, 1);
    }

    #[test]
    fn configured_fields_work_across_windows_and_require_an_active_scan() {
        let policy = Protection::from_request(&json!({"op":"document.extract",
            "redactPII":true, "redactFields":["Case ID"]}))
        .unwrap();
        let prefix = " ".repeat(443);
        let page = format!("{prefix}Case ID: WX-21 25\nNext page");
        let result = super::super::mask(&page, &policy, |_| Ok(vec![])).unwrap();
        assert_eq!(
            result,
            (format!("{prefix}Case ID: [REDACTED]\nNext page"), 1)
        );
        for request in [
            json!({"op":"document.extract","redactPII":false,"redactFields":["Case ID"]}),
            json!({"op":"document.ingest","reviewedPages":["Case ID: XY"],"redactFields":["Case ID"]}),
        ] {
            let err = crate::execute(request.to_string()).unwrap_err().to_string();
            assert!(err.contains("PII options") || err.contains("conflicting"));
        }
    }

    #[test]
    fn rejects_invalid_terms_without_echoing_secrets() {
        for terms in [
            json!([]),
            json!(null),
            json!([" "]),
            json!([42]),
            json!(["x".repeat(129)]),
            json!(vec!["secret"; 65]),
        ] {
            let Err(e) = Protection::from_request(
                &json!({"op":"document.extract","redactPII":true,"redactTerms":terms}),
            ) else {
                panic!()
            };
            assert!(!e.to_string().contains("secret"));
        }
        assert!(Protection::from_request(
            &json!({"op":"document.extract","redactPII":false,"redactTerms":["Alex"]})
        )
        .is_err());
    }
}

#[cfg(test)]
mod layout_tests {
    use crate::pii::Protection;
    use serde_json::json;

    #[test]
    fn exported_cells_preserve_mask_boundaries_and_literal_label_policy() {
        let html = "<table><tr><td>Passphrase</td><td>quiet torch moss orbit</td></tr>\
                    <tr><td>Secret code:</td>\n  <td>wind lantern</td></tr>\
                    <tr><td>Fee:</td><td>£45</td></tr></table>";
        let page = super::super::html(html);
        for (preset, expected) in [
            ("standard", "quiet torch moss orbit"),
            ("enhanced", "[REDACTED]"),
            ("contract", "[REDACTED]"),
        ] {
            let policy = Protection::from_request(&json!({"op":"document.extract",
                "redactPII":true, "piiProtection":preset, "redactFields":["Secret code"]}))
            .unwrap();
            let mask = |text| super::super::mask(text, &policy, |_| Ok(vec![])).unwrap().0;
            assert_eq!(
                mask(&page),
                format!("Passphrase\n{expected}\nSecret code:\n[REDACTED]\nFee:\n£45")
            );
            assert_eq!(
                mask("🧾\r\n Secret  Code：\r\n  印章  \r\nOK"),
                "🧾\r\n Secret  Code：\r\n  [REDACTED]  \r\nOK"
            );
            for plain in [
                "Secret code:\n\nPublic",
                "Change your passphrase\nPublic",
                "PIN\n",
                "Public",
            ] {
                assert_eq!(mask(plain), plain);
            }
        }
    }
}
