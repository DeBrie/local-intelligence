//! Optional high-recall rules augment, never replace, the BERT scan.
use crate::runtime::{onnx::Entity, Error};
use regex::Regex;
use serde_json::{json, Value};
use std::sync::LazyLock;

mod policy;
pub(crate) use policy::Protection;

// Patterns scan independently so that a partial match inside a different
// identifier cannot swallow its prefix and leave an unprotected suffix.
static RULES: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
    [
        ("url", r#"(?i)\b(?:https?://|ftp://|www\.)[^\s<>"']+"#),
        (
            "email_address",
            r"[\w%+'-]+(?:\.[\w%+'-]+)*@[\w-]+(?:\.[\w-]+)+",
        ),
        // A street suffix distinguishes a numbered address from a generic heading.
        ("address", concat!(
            r"(?i)\b[0-9]{1,6}[a-z]?(?:[ \t]+[\p{L}0-9'’.-]+){1,5}[ \t]+",
            r"(?:street|st|avenue|ave|road|rd|boulevard|blvd|drive|dr|lane|ln|way|court|ct|place|pl|highway|hwy)\b",
            r"(?:\.?[ ,\t]+(?:apt\.?|unit|suite|#)[ \t]*[a-z0-9-]+\b)?"
        )),
        ("mac_address", r"(?i)\b(?:[a-f0-9]{2}[:-]){5}[a-f0-9]{2}\b"),
        ("ip_address", r"\b(?:[0-9]{1,3}\.){3}[0-9]{1,3}\b"),
        (
            "ip_address",
            r"(?i)[a-f0-9:]*::[a-f0-9:]*|\b(?:[a-f0-9]{1,4}:){7}[a-f0-9]{1,4}\b",
        ),
        ("us_ssn", r"\b[0-9]{3}[- ][0-9]{2}[- ][0-9]{4}\b"),
        ("credit_card", r"\b[0-9](?:[ -]?[0-9]){12,18}\b"),
        (
            "iban_code",
            r"\b[A-Z]{2}[0-9]{2}(?: ?[A-Z0-9]{4}){2,7}(?: ?[A-Z0-9]{1,3})?\b",
        ),
        (
            "phone_number",
            r"(?:\+?[0-9]{1,3}[ .-]?)?(?:\([0-9]{3}\)|\b[0-9]{3})[ .-]?[0-9]{3}[ .-]?[0-9]{4}\b",
        ),
        ("phone_number", r"\+[1-9](?:[\p{Zs}\t().-]*[0-9]){7,14}\b"),
        (
            "coordinate",
            r"[-+]?\b[0-9]{1,2}\.[0-9]{3,},\s*[-+]?[0-9]{1,3}\.[0-9]{3,}\b",
        ),
        (
            "custom",
            r"(?i)\b[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}\b",
        ),
    ]
    .into_iter()
    .map(|(kind, pattern)| (kind, Regex::new(pattern).unwrap()))
    .collect()
});

// Require a field label for ambiguous values. Do not mask arbitrary numbers,
// capitalized headings, or prose about choosing a password.
static FIELDS: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
    [
        (
            "password",
            r"password|passwd|passcode|pwd|pin|api[ _-]?key|access[ _-]?token|secret(?:[ _-]?key)?",
            // Preserve punctuation inside credentials, even when it resembles a delimiter.
            // Quoted values may contain spaces and escaped quotes. On an unterminated
            // quote, cover the rest of the line rather than returning a partial value.
            r#""(?:\\[^\r\n]|[^"\\\r\n])*(?:"|[^\r\n]*$)|'(?:\\[^\r\n]|[^'\\\r\n])*(?:'|[^\r\n]*$)|\S+"#,
        ),
        ("us_ssn", r"ssn|social security(?: number)?", r"[0-9]{9}\b"),
        ("us_passport", r"passport(?: number| no\.?)?", r"[a-z0-9-]{6,15}\b"),
        ("us_license_plate", r"(?:license |licence |number )?plate(?: number)?", r"[a-z0-9-]{3,12}\b"),
        ("us_driver_license", r"driver'?s? licen[cs]e(?: number)?", r"[a-z0-9-]{4,24}\b"),
        ("us_bank_number", r"(?:bank )?(?:account|routing)(?: number| no\.?)?", r"[0-9-]{4,24}\b"),
        ("imei", r"imei", r"[0-9]{15,16}\b"),
        ("custom", r"user[ _-]?name|(?:employee|customer|user|patient|member|tax|national|student|device|policy|subscriber)[ _-]?(?:id|number|no\.?)|medical record number|mrn", r"[\w@.+/-]+"),
    ].into_iter().map(|(kind, label, pattern)| {
        // Numeric and ID patterns should also match quoted form or JSON fields.
        // Leave the opening quote outside the span. Passwords parse escapes themselves.
        let quote = if kind == "password" { "" } else { r#"["']?"# };
        let pattern = format!(r#"(?im)\b(?:{label})["']?(?:[ \t]*[:=#][ \t]*|[ \t]+is[ \t]+){quote}({pattern})"#);
        (kind, Regex::new(&pattern).unwrap())
    }).collect()
});

fn valid_card(value: &str) -> bool {
    let digits = value.bytes().filter(u8::is_ascii_digit);
    let sum: u32 = digits
        .rev()
        .enumerate()
        .map(|(i, d)| {
            let mut n = d - b'0';
            if i % 2 == 1 {
                n *= 2;
                if n > 9 {
                    n -= 9;
                }
            }
            u32::from(n)
        })
        .sum();
    sum > 0 && sum % 10 == 0
}

fn scan(text: &str, mut emit: impl FnMut(usize, usize, &'static str)) {
    // Stable sorting below breaks ties by scan order. Prefer an explicit
    // field (e.g. bank account) over a phone-shaped number of the same length.
    for (kind, pattern) in FIELDS.iter() {
        for captures in pattern.captures_iter(text) {
            let m = captures.get(1).unwrap();
            let raw = m.as_str();
            let (start, end) = if raw.starts_with(['"', '\''])
                && raw.len() > 2
                && raw.as_bytes().first() == raw.as_bytes().last()
            {
                (m.start() + 1, m.end() - 1)
            } else {
                (m.start(), m.end())
            };
            emit(start, end, kind);
        }
    }
    for captures in policy::BIRTH.captures_iter(text) {
        let birth = captures.get(1).unwrap();
        emit(birth.start(), birth.end(), "date_time");
    }
    for (kind, pattern) in RULES.iter() {
        for m in pattern.find_iter(text) {
            let value = m.as_str();
            let value = match *kind {
                "url" => value.trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '}']),
                "ip_address" => {
                    let word = |c: char| c.is_alphanumeric() || c == '_';
                    if value == "::"
                        || value.parse::<std::net::IpAddr>().is_err()
                        || text[..m.start()].ends_with(word)
                        || text[m.end()..].starts_with(word)
                    {
                        continue;
                    }
                    value
                }
                "credit_card" if !valid_card(value) => continue,
                "coordinate" => {
                    let Some((a, b)) = value.split_once(',') else {
                        continue;
                    };
                    if !a.parse::<f64>().is_ok_and(|v| v.abs() <= 90.0)
                        || !b.trim().parse::<f64>().is_ok_and(|v| v.abs() <= 180.0)
                    {
                        continue;
                    }
                    value
                }
                _ => value,
            };
            emit(m.start(), m.start() + value.len(), kind);
        }
    }
}

struct Span {
    start: usize,
    end: usize,
    rule: Option<&'static str>,
    model: Option<(&'static str, f32)>,
}

pub(super) fn respond(
    text: &str,
    model: Vec<Entity>,
    protection: &Protection,
    redact: bool,
) -> Result<Value, Error> {
    // Map only model endpoints, not every code unit of a potentially large
    // whitespace-padded input. The tokenizer limits this to 510 content tokens.
    let mut offsets: std::collections::BTreeMap<_, _> = model
        .iter()
        .flat_map(|e| [e.start_index, e.end_index])
        .map(|n| (n, 0usize))
        .collect();
    let mut chars = text.char_indices();
    let mut offset = 0;
    for (&index, byte) in &mut offsets {
        while offset < index {
            let Some((_, c)) = chars.next() else {
                return Err(Error::Invalid("Invalid PII offsets"));
            };
            offset += c.len_utf16() as i32;
        }
        if offset != index {
            return Err(Error::Invalid("Invalid PII offsets"));
        }
        *byte = text.len() - chars.as_str().len();
    }
    let mut spans = Vec::new();
    let dates = protection.contract_dates(text);
    for entity in model {
        let start = offsets[&entity.start_index];
        let end = offsets[&entity.end_index];
        if end <= start {
            return Err(Error::Invalid("Invalid PII offsets"));
        }
        if entity.kind == "date_time" && dates.contains(start, end) {
            continue;
        }
        spans.push(Span {
            start,
            end,
            rule: None,
            model: Some((entity.kind, entity.confidence)),
        });
    }
    protection.scan(text, |start, end, kind| {
        spans.push(Span {
            start,
            end,
            rule: Some(kind),
            model: None,
        })
    });
    spans.sort_by_key(|s| (s.start, std::cmp::Reverse(s.end)));
    let mut merged: Vec<Span> = Vec::new();
    for span in spans {
        if let Some(last) = merged.last_mut().filter(|last| last.end > span.start) {
            last.end = last.end.max(span.end);
            last.rule = last.rule.or(span.rule);
            last.model = match (last.model, span.model) {
                (Some((k, a)), Some((_, b))) => Some((k, a.min(b))),
                (a, b) => a.or(b),
            };
        } else {
            merged.push(span);
        }
    }
    let mut cursor = 0;
    if redact {
        let mut output = String::with_capacity(text.len());
        for s in &merged {
            output.push_str(&text[cursor..s.start]);
            output.push_str("[REDACTED]");
            cursor = s.end;
        }
        output.push_str(&text[cursor..]);
        return Ok(json!({"redactedText":output, "redactions":merged.len()}));
    }
    let mut entities = Vec::new();
    let mut utf16 = 0;
    for s in merged {
        let start = utf16 + text[cursor..s.start].encode_utf16().count();
        utf16 = start + text[s.start..s.end].encode_utf16().count();
        cursor = s.end;
        let source = match (s.rule, s.model) {
            (Some(_), Some(_)) => "mixed",
            (Some(_), _) => "rule",
            _ => "model",
        };
        // Ten bare digits can just as easily be a financial identifier.
        // Retain the contextual model label while masking the complete range.
        let kind = match (s.rule, s.model) {
            (Some("phone_number"), Some((label, _)))
                if text[s.start..s.end].bytes().all(|b| b.is_ascii_digit()) =>
            {
                label
            }
            (Some(label), _) | (None, Some((label, _))) => label,
            (None, None) => unreachable!("a span must have a source"),
        };
        entities.push(json!({"type": kind,
            "startIndex":start, "endIndex":utf16, "source":source,
            "confidence":s.model.map_or(1.0,|(_,confidence)|confidence)}));
    }
    Ok(Value::Array(entities))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(start_index: i32, end_index: i32) -> Entity {
        Entity {
            kind: "person",
            confidence: 0.75,
            start_index,
            end_index,
        }
    }

    fn enhanced() -> Protection {
        Protection::from_request(&json!({"op":"pii.redact"})).unwrap()
    }

    fn masked(text: &str) -> String {
        respond(text, vec![], &enhanced(), true).unwrap()["redactedText"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    #[test]
    fn dates_require_contract_context_and_a_date_label() {
        let policy =
            Protection::from_request(&json!({"op":"pii", "piiProtection":"contract"})).unwrap();
        for (prefix, date, preserved) in [
            ("🌱 The service agreement expires on ", "30 June 2027", true),
            ("Contract renewal date: ", "June 30, 2027", true),
            ("Lease is effective from ", "2027-06-30", true),
            ("Passport expires on ", "30 June 2027", false),
            ("Expires on ", "30 June 2027", false),
            ("Contract expires on ", "30/06/2027", false),
            ("Contract expires on ", "2027-06-30-ABC", false),
            ("Contract expires on\n", "30 June 2027", false),
        ] {
            let text = format!("{prefix}{date}.");
            let start = prefix.encode_utf16().count() as i32;
            let end = start + date.encode_utf16().count() as i32;
            let entity = || Entity {
                kind: "date_time",
                ..model(start, end)
            };
            let result = respond(&text, vec![entity()], &policy, true).unwrap();
            assert_eq!(result["redactions"], usize::from(!preserved), "{text}");
            // A second overlapping entity or an enhanced-only scan must still mask.
            for result in [
                respond(&text, vec![entity(), model(start, end)], &policy, true),
                respond(&text, vec![entity()], &enhanced(), true),
            ] {
                assert_eq!(
                    result.unwrap()["redactedText"],
                    format!("{prefix}[REDACTED].")
                );
            }
        }
    }

    #[test]
    fn birth_dates_are_masked_even_if_the_model_misses_them() {
        for (prefix, date) in [
            ("DOB: ", "30 June 2027"),
            ("Date of birth is ", "June 30, 1991"),
            ("Born on ", "30/06/1991"),
            ("birth_date=", "1991-06-30"),
            ("dateOfBirth: ", "19910630"),
        ] {
            let text = format!("{prefix}{date}.");
            assert_eq!(masked(&text), format!("{prefix}[REDACTED]."));
        }
        assert_eq!(masked("DOB: unknown"), "DOB: unknown");
    }

    #[test]
    fn literal_terms_override_date_preservation_and_have_utf16_offsets() {
        let policy = Protection::from_request(&json!({"op":"pii", "piiProtection":"contract",
            "redactTerms":["30 june 2027", "a+b", "aba"]}))
        .unwrap();
        let text = "🌱 A+B. Agreement expires on 30 June 2027. ABABA";
        let spans = respond(text, vec![], &policy, false).unwrap();
        assert_eq!(spans[0]["type"], "custom");
        assert_eq!(spans[0]["startIndex"], 3);
        assert_eq!(spans[0]["endIndex"], 6);
        assert_eq!(
            respond(text, vec![], &policy, true).unwrap(),
            json!({"redactedText":"🌱 [REDACTED]. Agreement expires on [REDACTED]. [REDACTED]","redactions":3})
        );
        for value in [
            json!([]),
            json!(null),
            json!(["secret", " "]),
            json!(["secret".repeat(22)]),
        ] {
            let request = json!({"op":"pii.redact", "redactTerms":value});
            let Err(err) = Protection::from_request(&request) else {
                panic!("invalid terms accepted")
            };
            assert!(!err.to_string().contains("secret"));
        }
    }

    #[test]
    fn individual_rules_have_exact_utf16_ranges_and_types() {
        for (kind, identifier) in [
            ("email_address", "renée+test@sub.example.net"),
            ("phone_number", "+44 20 7946 0123"),
            ("phone_number", "(212) 555-0101"),
            ("us_ssn", "222-33-4444"),
            ("credit_card", "4111 1111 1111 1111"),
            ("iban_code", "GB82 WEST 1234 5698 7654 32"),
            ("url", "https://sub.example.net/me?code=008&x=true"),
            ("ip_address", "192.0.2.5"),
            ("ip_address", "2001:db8::1"),
            ("ip_address", "::1"),
            ("mac_address", "01:23:45:67:89:ab"),
            ("coordinate", "-41.2934, 174.7856"),
            ("address", "42 West Main Street, Apt. 4B"),
            ("custom", "74657374-0000-4040-8000-0123456789ab"),
        ] {
            let text = format!("🌱 {identifier}!");
            let entities = respond(&text, vec![], &enhanced(), false).unwrap();
            assert_eq!(
                entities,
                json!([{"type":kind,"startIndex":3,
                "endIndex":3+identifier.encode_utf16().count(),"confidence":1.0,
                "source":"rule"}]),
                "{kind}"
            );
            assert_eq!(masked(&text), "🌱 [REDACTED]!");
        }
    }

    #[test]
    fn preserves_complete_model_and_rule_union_across_overlaps() {
        let text = "🌱 pre:user@example.org-tail and Amy";
        // Model captures both sides of the email, including an extra prefix,
        // and a later unrelated name. No part of the overlap can leak.
        let start = text.find(" and").unwrap();
        let end = text[..start].encode_utf16().count() as i32;
        let input = || vec![model(3, 10), model(end - 4, end), model(end + 5, end + 8)];
        let entities = respond(text, input(), &enhanced(), false).unwrap();
        assert_eq!(
            entities,
            json!([
                {"startIndex":3,"endIndex":end,"type":"email_address","source":"mixed","confidence":0.75},
                {"startIndex":end+5,"endIndex":end+8,"type":"person","source":"model","confidence":0.75}
            ])
        );
        let result = respond(text, input(), &enhanced(), true).unwrap();
        assert_eq!(
            result,
            json!({"redactedText":"🌱 [REDACTED] and [REDACTED]","redactions":2})
        );
        assert_eq!(
            masked("https://example.net/?email=jane@example.org"),
            "[REDACTED]"
        );
    }

    #[test]
    fn ambiguous_numbers_keep_context_and_full_mask() {
        let text = "account number: 1234567890";
        let result = respond(text, vec![], &enhanced(), false).unwrap();
        assert_eq!(result[0]["type"], "us_bank_number");
        assert_eq!(masked(text), "account number: [REDACTED]");
        let digits = "1234567890";
        let bank = || Entity {
            kind: "us_bank_number",
            ..model(0, 10)
        };
        let result = respond(digits, vec![bank()], &enhanced(), false).unwrap();
        assert_eq!(result[0]["type"], "us_bank_number");
        assert_eq!(result[0]["source"], "mixed");
        assert_eq!(masked(digits), "[REDACTED]");
    }

    #[test]
    fn sensitive_fields_include_punctuation_and_escaped_content() {
        for (text, expected) in [
            ("API key: foo;bar,with+data", "API key: [REDACTED]"),
            ("PIN is 4312", "PIN is [REDACTED]"),
            (
                "Password = 'two words, separated;'",
                "Password = '[REDACTED]'",
            ),
            (
                r#"{"password":"x\"y z,;","status":true}"#,
                r#"{"password":"[REDACTED]","status":true}"#,
            ),
            ("Password: \"unterminated secret", "Password: [REDACTED]"),
            ("employee ID: AB-0789", "employee ID: [REDACTED]"),
            (
                r#"{"employee_id":"AB-0789","username":"name.test"}"#,
                r#"{"employee_id":"[REDACTED]","username":"[REDACTED]"}"#,
            ),
            ("Passport: 'K76543210'", "Passport: '[REDACTED]'"),
            ("username = admin.example", "username = [REDACTED]"),
            ("routing number: 123456789", "routing number: [REDACTED]"),
            ("passport number: K76543210", "passport number: [REDACTED]"),
            ("IMEI: 123456789012345", "IMEI: [REDACTED]"),
        ] {
            assert_eq!(masked(text), expected);
        }
    }

    #[test]
    fn rules_leave_common_nonidentifiers_alone() {
        for text in [
            "The meeting starts at 12:30:45 on 2026-04-12.",
            "Build 1.2.3 was delivered on time.",
            "std::path::Path, Rust :: operator, crate::abc, a::test",
            "Please choose a strong password before you sign in.",
            "Returns and Refunds. Hello World!",
            "Over 1000 orders were completed with zero returns.",
            "Version 199.292.321.199, coordinates 92.1234, 50.1234",
            "0000 0000 0000 0000 and 1234 5678 9012 3456",
            "💬 support@example and a plain @username",
        ] {
            assert_eq!(masked(text), text);
        }
    }

    #[test]
    fn refuses_out_of_bounds_and_surrogate_offsets() {
        for (start, end) in [(-1, 2), (0, 1), (1, 3), (3, 2), (2, 2), (2, 4)] {
            assert!(respond("🌱x", vec![model(start, end)], &enhanced(), true).is_err());
        }
    }

    #[test]
    #[ignore = "requires dist/benchmarks and ONNX Runtime"]
    fn pii_redact_scans_before_returning_and_rejects_truncation() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/benchmarks");
        let text = "🌱 API key: a,b;c!
See https://example.net/private";
        let mut v = json!({"op":"pii.redact", "text":text, "modelRoot":root, "minConfidence":1.0});
        let result = crate::execute(v.to_string()).unwrap();
        let data: Value = serde_json::from_str(&result).unwrap();
        assert_eq!(data.as_object().unwrap().len(), 2);
        assert!(data["redactions"].as_u64().unwrap() >= 2);
        assert!(data["redactedText"]
            .as_str()
            .unwrap()
            .contains("[REDACTED]"));
        assert!(!result.contains("a,b;c") && !result.contains("example.net"));
        v["op"] = json!("pii");
        v["piiProtection"] = json!("enhanced");
        let spans: Value = serde_json::from_str(&crate::execute(v.to_string()).unwrap()).unwrap();
        assert!(spans
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["source"].is_string()));
        v["piiProtection"] = json!("standard");
        let standard = crate::execute(v.to_string()).unwrap();
        v.as_object_mut().unwrap().remove("piiProtection");
        assert_eq!(crate::execute(v.to_string()).unwrap(), standard);
        v["op"] = json!("pii.redact");
        v["text"] = json!(format!("{} {}", "word ".repeat(512), text));
        let err = crate::execute(v.to_string()).unwrap_err().to_string();
        assert!(!err.contains("a,b;c"));
    }

    #[test]
    fn rejects_unsupported_protections_without_echoing_content() {
        let v = json!({"op":"pii.redact","redactTerm":["secret-value"]});
        let err = crate::execute(v.to_string()).unwrap_err().to_string();
        assert_eq!(err, "Unsupported pii.redact option");
    }

    #[test]
    fn validates_policy_and_keeps_raw_detection_opt_in() {
        assert!(!Protection::from_request(&json!({"op":"pii"}))
            .unwrap()
            .has_rules());
        assert!(enhanced().has_rules());
        assert!(
            !Protection::from_request(&json!({"op":"pii.redact","piiProtection":"standard"}))
                .unwrap()
                .has_rules()
        );
        for v in [
            json!({"op":"pii","piiProtection":null}),
            json!({"op":"pii","piiProtection":true}),
            json!({"op":"pii","piiProtection":"misspelled"}),
            json!({"op":"document.ingest","piiProtection":"enhanced","redactPII":false}),
            json!({"op":"sentiment","piiProtection":"enhanced"}),
        ] {
            assert!(Protection::from_request(&v).is_err());
        }
    }
}
