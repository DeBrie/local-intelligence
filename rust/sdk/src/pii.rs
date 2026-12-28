//! Optional high-recall rules augment, never replace, the BERT scan.
use crate::runtime::{onnx::Entity, Error};
use regex::Regex;
use serde_json::{json, Value};
use std::sync::LazyLock;

mod context;
mod disclosures;
mod form_labels;
mod identity;
pub(crate) mod learned;
mod policy;
mod structured;
pub(crate) use policy::Protection;

// Patterns scan independently so that a partial match inside a different
// identifier cannot swallow its prefix and leave an unprotected suffix.
static RULES: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
    [
        ("url", r#"(?i)\b(?:https?://|ftp://|www\.)[^\s<>"']+"#),
        (
            "email_address",
            concat!(
                r"(?i)[\w%+'-]+(?:[ \t]?[.．][\w%+'-]+)*",
                r"[\p{Zs}\t]{0,3}(?:[@＠]|\[at\]|\(at\))[\p{Zs}\t]{0,3}",
                r"[\w-]+(?:(?:[\p{Zs}\t]|\r?\n[ \t]{0,3})[\w-]+)?",
                r"[\p{Zs}\t]{0,3}(?:[.．]|\[dot\]|\(dot\))[\p{Zs}\t]{0,3}[\w-]+",
                r"(?:(?:[.．]|[ \t]?(?:\[dot\]|\(dot\))[ \t]?)[\w-]+)*"
            ),
        ),
        // A street suffix distinguishes a numbered address from a generic heading.
        ("address", concat!(
            r"(?i)\b[0-9]{1,6}[a-z]?(?:[ \t]+[\p{L}0-9'’.-]+){1,5}[ \t]+",
            r"(?:street|st|avenue|ave|road|rd|boulevard|blvd|drive|dr|lane|ln|way|court|ct|place|pl|highway|hwy|parkway|pkwy|square|terrace|trail|circle|alley|crescent|gardens|plaza|row|mews|grove|wharf|walk|rise|close|heights)\b",
            r"(?:\.?[ ,\t]+(?:ap(?:artment|t\.?)|unit|suite|ste\.?|flat|#)[ \t]*[a-z0-9-]+\b)?"
        )),
        ("address", r"(?i)\b(?:p\.?[ \t]*o\.?|post[ \t]+office)[ \t]+box[ \t]+[0-9][\w-]*"),
        ("mac_address", r"(?i)\b(?:[a-f0-9]{2}[:-]){5}[a-f0-9]{2}\b"),
        ("ip_address", r"\b(?:[0-9]{1,3}\.){3}[0-9]{1,3}\b"),
        (
            "ip_address",
            r"(?i)[a-f0-9:]*::[a-f0-9:]*|\b(?:[a-f0-9]{1,4}:){7}[a-f0-9]{1,4}\b",
        ),
        ("us_ssn", r"\b[0-9]{3}[- .‐‑–][0-9]{2}[- .‐‑–][0-9]{4}\b"),
        (
            "iban_code",
            r"\b[A-Z]{2}[0-9]{2}(?:[ -]?[A-Z0-9]{4}){2,7}(?:[ -]?[A-Z0-9]{1,3})?\b",
        ),
        (
            "phone_number",
            r"(?:\+?[0-9]{1,3}[\p{Zs}.‐‑–-]?)?(?:\([0-9]{3}\)|\b[0-9]{3})[\p{Zs}.‐‑–-]?[0-9]{3}[\p{Zs}.‐‑–-]?[0-9]{4}\b",
        ),
        // Allow OCR's letter O for zero only on international numbers.
        ("phone_number", r"[+＋][1-9](?:[\p{Zs}\t().‐‑–-]*[0-9Oo]){7,14}\b"),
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
// If a quoted value is unterminated, err on the side of masking the whole line.
const QUOTED: &str =
    r#""(?:\\[^\r\n]|""|[^"\\\r\n])*(?:"|[^\r\n]*$)|'(?:\\[^\r\n]|''|[^'\\\r\n])*(?:'|[^\r\n]*$)"#;

static FIELDS: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
    let credential = format!(r"{QUOTED}|\S+");
    // Allow OCR gaps inside a known ID label, never across lines. The
    // identifier suffix and assignment delimiter remain mandatory.
    let owners = [
        "employee",
        "customer",
        "user",
        "patient",
        "member",
        "tax",
        "national",
        "student",
        "device",
        "policy",
        "subscriber",
        "vehicle",
    ]
    .map(|label| {
        label
            .chars()
            .map(|c| c.to_string())
            .collect::<Vec<_>>()
            .join(r"[ \t]?")
    })
    .join("|");
    let identifier = format!(
        r"user[ _-]?name|(?:{owners}|medical[ _-]?record|health[ _-]?plan[ _-]?beneficiary)[ _-]?(?:[i1l][ _-]?d(?:entifier)?|number|code|no\.?)|mrn|vin"
    );
    let line = format!(r"{QUOTED}|[^\r\n]+");
    [
        (
            "password",
            r"(?:[a-z][a-z0-9_]*_|new[ -]?)?(?:passw[o0]rd|pass[ _-]?phrase|passwd|pwd)|(?:backup|recovery|rescue)[ _-]?(?:key|code)|contraseña|mot de passe|passwort|senha|пароль|密码|パスワード|كلمة المرور",
            line.as_str(),
        ),
        (
            "password",
            r"passcode|pin|otp|(?:[a-z][a-z0-9_]*_)?(?:api[ _-]?(?:key|token|secret)|token(?:[ _-]?id)?|(?:access|refresh|session|auth|bearer)[ _-]?token|(?:client[ _-]?)?secret(?:[ _-]?(?:access[ _-]?)?key)?)",
            credential.as_str(),
        ),
        ("custom", r"(?:http[ _-]?)?cookie", line.as_str()),
        ("person", r"(?:(?:full|first|middle|last|given|family|patient|employee|customer)[ _-]?)?name|surname|acc[o0]unt[ _-]?holder|contact person|employee|client|customer|patient|applicant|recipient|tenant|policyholder|attendee|candidate|payee|participant|next of kin|membre|adhérent|bénéficiaire|solicitante|beneficiario|nombre(?: completo| del cliente)?|nom(?: complet| du client| et prénom)?|nome(?: completo)?|contacto|ansprechpartner|контакт|имя|ім['’ʼ]я|прізвище|фамилия|прізвище та ім['’ʼ]я|повне ім['’ʼ]я|піб", r"(?-i:[\p{Lu}\p{Lt}][\p{L}\p{M}'’\-]*(?:[\p{Zs}\t]+(?:[\p{Lu}]\.|de|da|di|del|dos|das|van|von|der|la|al|[\p{Lu}\p{Lt}][\p{L}\p{M}'’\-]*)){0,4})\b"),
        // Explicit script-specific labels for names without capitalization.
        ("person", r"お名前|氏名|姓名|担当者(?:名)?|申請者(?:名)?|联系人|聯絡人", r"[\p{Han}\p{Hiragana}\p{Katakana}ー々・]+(?:[\p{Zs}\t]+[\p{Han}\p{Hiragana}\p{Katakana}ー々・]+){0,3}"),
        ("person", r"الاسم(?: الكامل)?", r"[\p{Arabic}&&\p{L}][\p{Arabic}\p{M}&&[\p{L}\p{M}]]*(?:[\p{Zs}\t]+[\p{Arabic}&&\p{L}][\p{Arabic}\p{M}&&[\p{L}\p{M}]]*){0,4}"),
        ("financial", r"cvv2?|cvc2?|card[ _-]?security[ _-]?code", r"[0-9]{3,4}\b"),
        ("us_ssn", r"ssn|social security(?: number)?", r"[0-9]{9}\b"),
        ("us_passport", r"passport(?: number| no\.?)?", r"[a-z0-9-]{6,15}\b"),
        ("us_license_plate", r"(?:license |licence |number )?plate(?: number)?", r"[a-z0-9-]{3,12}\b"),
        ("us_driver_license", r"driver'?s? licen[cs]e(?: number)?", r"[a-z0-9-]{4,24}\b"),
        ("us_bank_number", r"(?:bank )?(?:account|routing)(?: number| no\.?)?", r"[0-9-]{4,24}\b"),
        ("imei", r"imei", r"[0-9]{15,16}\b"),
        ("custom", identifier.as_str(), r"[\w@.+/-]+"),
    ].into_iter().map(|(kind, label, pattern)| {
        // Numeric and ID patterns should also match quoted form or JSON fields.
        // Leave the opening quote outside the span. Credentials and cookies parse escapes themselves.
        let quote = if pattern.starts_with(QUOTED) { "" } else { r#"["']?"# };
        let pattern = format!(r#"(?imR)\b(?:{label})["']?(?:\*\*)?(?:[\p{{Zs}}\t]*[:：=＝#|](?:\*\*)?[\p{{Zs}}\t]*|[ \t]+is[ \t]+){quote}({pattern})"#);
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
    sum > 0 && sum.is_multiple_of(10)
}

// The digit matcher can greedily include a following month or another
// numeric field. Retry only complete groups, never a prefix of a digit run.
fn card_end(text: &str, start: usize, value: &str) -> Option<usize> {
    static EXPIRY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^[\p{Zs}\t]+(?:0?[1-9]|1[0-2])[ \t]*[/\-][ \t]*(?:20)?\d{2}\b").unwrap()
    });
    let mut best = None;
    let mut count = 0;
    for (i, c) in value.char_indices() {
        if !c.is_ascii_digit() {
            continue;
        }
        count += 1;
        let end = i + 1;
        if count >= 13
            && !value[end..].starts_with(|next: char| next.is_ascii_digit())
            && valid_card(&value[..end])
        {
            let offset = start + end;
            if let Some(expiry) = EXPIRY.find(&text[offset..]) {
                return Some(offset + expiry.end());
            }
            best = Some(offset);
        }
    }
    best
}

fn scan_cards(text: &str, mut emit: impl FnMut(usize, usize, &'static str)) {
    static CARD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\b[0-9](?:(?:[\p{Zs}‐‑–-]|\r?\n[ \t]{0,3})?[0-9]){12,18}\b").unwrap()
    });
    let digit_count = |s: &str| s.bytes().filter(u8::is_ascii_digit).count();
    let mut cursor = 0;
    let mut covered = 0;
    let mut digits = 0;
    while let Some(m) = CARD.find_at(text, cursor) {
        // A leading quantity can absorb part of a card, even forming a
        // valid checksum. Retry at the next group boundary in either case.
        cursor = m.start() + 1; // The first byte is always an ASCII digit.
        let Some(end) = card_end(text, m.start(), m.as_str()) else {
            continue;
        };
        if end <= covered {
            continue;
        }
        let count = digit_count(&text[m.start()..end]);
        // A suffix plus a one- or two-digit quantity can also pass Luhn.
        // Prefer the longer match there, but never discard a trailing
        // group of three or more digits from another valid candidate.
        if m.start() < covered && count < digits && digit_count(&text[covered..end]) < 3 {
            continue;
        }
        emit(m.start(), end, "credit_card");
        covered = end;
        digits = count;
    }
}

fn scan_fields(
    text: &str,
    kind: &'static str,
    pattern: &Regex,
    mut emit: impl FnMut(usize, usize, &'static str),
) {
    for captures in pattern.captures_iter(text) {
        let m = captures.get(1).unwrap();
        let raw = m.as_str().trim_end();
        // In prose "ID is required" describes the field rather than
        // assigning it. Quoted values and explicit field assignments still win.
        if kind == "custom"
            && text[captures.get(0).unwrap().start()..m.start()]
                .to_ascii_lowercase()
                .ends_with(" is ")
            && matches!(
                raw.trim_end_matches('.').to_ascii_lowercase().as_str(),
                "required" | "optional" | "missing" | "needed"
            )
        {
            continue;
        }
        let (start, end) = if raw.starts_with(['"', '\''])
            && raw.len() > 2
            && raw.as_bytes().first() == raw.as_bytes().last()
        {
            (m.start() + 1, m.start() + raw.len() - 1)
        } else {
            (m.start(), m.start() + raw.len())
        };
        if start < end {
            emit(start, end, kind);
        }
    }
}

fn scan(text: &str, mut emit: impl FnMut(usize, usize, &'static str)) {
    // Stable sorting below breaks ties by scan order. Prefer an explicit
    // field (e.g. bank account) over a phone-shaped number of the same length.
    for (kind, pattern) in FIELDS.iter() {
        scan_fields(text, kind, pattern, &mut emit);
    }
    for captures in policy::BIRTH.captures_iter(text) {
        let birth = captures.get(1).unwrap();
        emit(birth.start(), birth.end(), "date_time");
    }
    structured::scan(text, &mut emit);
    form_labels::scan(text, &mut emit);
    identity::scan(text, &mut emit);
    context::scan(text, &mut emit);
    disclosures::scan(text, &mut emit);
    scan_cards(text, &mut emit);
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
                "phone_number" if value.bytes().filter(u8::is_ascii_digit).count() < 7 => continue,
                _ => value,
            };
            let end = m.start() + value.len();
            let end = match *kind {
                "phone_number" => structured::phone_end(text, end),
                "address" => structured::address_end(text, end),
                _ => end,
            };
            emit(m.start(), end, kind);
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
        if protection.retain_model_span(text, &dates, entity.kind, start, end) {
            continue;
        }
        spans.push(Span {
            start,
            end,
            rule: None,
            model: Some((entity.kind, entity.confidence)),
        });
    }
    protection.scan_model(text, |start, end, kind, confidence| {
        spans.push(Span {
            start,
            end,
            rule: None,
            model: Some((kind, confidence)),
        })
    });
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
                // A wider binary model span should not erase a known BERT label.
                (Some((k, a)), Some((other, b))) => {
                    Some((if k == "custom" { other } else { k }, a.min(b)))
                }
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
                if label != "custom"
                    && text[s.start..s.end].bytes().all(|b| b.is_ascii_digit()) =>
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
            ("Passport expiry / contract end date: ", "2033-01-17", false),
            ("Delivery window: ", "09:30", false),
            ("The warranty ends on ", "30 June 2027", false),
            ("Workshop opens ", "14:00", false),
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
    fn configured_fields_mask_literal_labels_on_all_presets() {
        let text = "🌱 Case (A+B): South West 42\r\nSubcase (A+B): visible\r\n{\"tag\":\"a\\\"b c\",\"ok\":true}\nTAG = 'X-21'";
        for preset in ["standard", "enhanced", "contract", "business"] {
            let policy =
                Protection::from_request(&json!({"op":"pii.redact","piiProtection":preset,
                "redactFields":["case (A+B)", "tag"]}))
                .unwrap();
            assert!(policy.needs_merge());
            assert_eq!(
                respond(text, vec![], &policy, true).unwrap(),
                json!({
                    "redactedText":"🌱 Case (A+B): [REDACTED]\r\nSubcase (A+B): visible\r\n{\"tag\":\"[REDACTED]\",\"ok\":true}\nTAG = '[REDACTED]'",
                    "redactions":3
                })
            );
            let spans = respond(text, vec![], &policy, false).unwrap();
            assert_eq!(spans[0]["type"], "custom");
            assert_eq!(spans[0]["source"], "rule");
            assert_eq!(
                spans[0]["startIndex"],
                "🌱 Case (A+B): ".encode_utf16().count()
            );
        }
        assert_eq!(
            masked("Case (A+B): South West 42"),
            "Case (A+B): South West 42"
        );
    }

    #[test]
    fn invalid_field_policies_fail_without_echoing_labels() {
        for fields in [
            json!([]),
            json!(null),
            json!([true]),
            json!([" "]),
            json!(["private:key"]),
            json!(["private\nkey"]),
            json!(["x".repeat(129)]),
            json!(vec!["private"; 65]),
        ] {
            let err = crate::execute(json!({"op":"pii.redact","redactFields":fields}).to_string())
                .unwrap_err();
            assert!(!err.to_string().contains("private"));
            assert!(err.to_string().contains("redactFields"));
        }
    }

    #[test]
    fn noisy_and_multilingual_forms_respect_field_boundaries() {
        for (text, expected) in [
            ("Mail: jamie ＠ example.org.", "Mail: [REDACTED]."),
            ("+33 1 40 2O 35 98", "[REDACTED]"),
            ("D0B = 1989-01-28", "D0B = [REDACTED]"),
            (
                "Fecha de nacimiento: 6 de marzo de 2004",
                "Fecha de nacimiento: [REDACTED]",
            ),
            ("Contraseña: \"el gato\"", "Contraseña: \"[REDACTED]\""),
            ("Имя: Елена Петрова", "Имя: [REDACTED]"),
            ("姓名： 王明\n地址", "姓名： [REDACTED]\n地址"),
            ("الاسم الكامل: أحمد يونس، ٢", "الاسم الكامل: [REDACTED]، ٢"),
            ("mail: maria@sam ple.org", "mail: [REDACTED]"),
            (
                "mail: maria@sample.org next.page",
                "mail: [REDACTED] next.page",
            ),
            ("Emplo yee Number: ZN-722", "Emplo yee Number: [REDACTED]"),
            ("申請者名：鈴木太郎", "申請者名：[REDACTED]"),
            ("Імʼя: Ірина Петренко", "Імʼя: [REDACTED]"),
            ("student code: SW_813", "student code: [REDACTED]"),
        ] {
            assert_eq!(masked(text), expected, "{text}");
        }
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
            ("Full name: María O’Neill.", "Full name: [REDACTED]."),
            ("Name: Ada M. Lovelace", "Name: [REDACTED]"),
            (
                r#"{"first_name":"Daniël","lastName":"Gómez"}"#,
                r#"{"first_name":"[REDACTED]","lastName":"[REDACTED]"}"#,
            ),
            ("Cookie: part=one; session=two", "Cookie: [REDACTED]"),
            ("CVC: 042", "CVC: [REDACTED]"),
            (
                "medical_record_number: ZP-53",
                "medical_record_number: [REDACTED]",
            ),
            (
                "Health plan beneficiary number: CK-23",
                "Health plan beneficiary number: [REDACTED]",
            ),
        ] {
            assert_eq!(masked(text), expected);
        }
    }

    #[test]
    fn cards_after_numeric_fields_keep_complete_utf16_spans() {
        for (prefix, card, suffix) in [
            ("🌱 Order 2 ", "4111 1111 1111 1111", " 02 items"),
            ("Order 12345 ", "4111 1111 1111 1111 03/32", ""),
            ("Order 101\u{a0}", "4111111111111111", "."),
            ("Batch 2\n", "4111 1111\n1111 1111", ""),
        ] {
            let text = format!("{prefix}{card}{suffix}");
            assert_eq!(masked(&text), format!("{prefix}[REDACTED]{suffix}"));
            let spans = respond(&text, vec![], &enhanced(), false).unwrap();
            let start = prefix.encode_utf16().count();
            assert_eq!(spans[0]["type"], "credit_card");
            assert_eq!(spans[0]["startIndex"], start);
            assert_eq!(spans[0]["endIndex"], start + card.encode_utf16().count());
        }
        // Both the leading 16 digits and the trailing 16 pass Luhn.
        assert_eq!(masked("3000 4111 1111 1111 1111"), "[REDACTED]");
        // Even a longer preceding candidate can leave a whole group exposed.
        assert_eq!(masked("12340 4111 1111 1111 1111"), "[REDACTED]");
        assert_eq!(masked("22224111111111111111"), "22224111111111111111");
    }

    #[test]
    fn protects_grouped_cards_and_credentials_even_without_model_results() {
        for preset in ["enhanced", "contract", "business"] {
            let policy = Protection::from_request(&json!({
                "op":"pii", "piiProtection":preset, "redactFields":["tag"]
            }))
            .unwrap();
            for (prefix, value, suffix) in [
                ("Card: ", "4111 1111 1111 1111 02/32", ""),
                ("Payment: ", "4012888888881881 11/30", ""),
                ("Pay ", "4111 1111 1111 1111", " 02 items"),
                ("Password: ", "correct horse battery staple", "\r\nDone"),
                ("Passphrase: ", "the first voyage", ""),
                ("password='", "it''s''only", "'"),
                ("tag='", "one''two", "'"),
                ("tag=\"", "one\"\"two", "\""),
                ("Authorization: Basic ", "YWFh", ""),
                ("Authorization: ApiKey ", "token+abc", ""),
                ("Token: ", "sample#45-r", ""),
                ("DB_PASSWORD=", "one two three", ""),
                ("AWS_SECRET_ACCESS_KEY=", "fake/EXAMPLE+key", ""),
                ("PIN: ", "32 67", ""),
                ("Your CID is ", "0823", ""),
                ("Security code: ", "726", ""),
                ("Use code ", "401356", " to log in."),
                ("Login: ", "robin.sparrow_22", ""),
                ("Door code for the locker: ", "661177", ""),
                ("Recovery key: ", "recover-bravo-73", ""),
                ("La clave de acceso es ", "Li#444alpha", ""),
            ] {
                let text = format!("{prefix}{value}{suffix}");
                assert_eq!(
                    respond(&text, vec![], &policy, true).unwrap()["redactedText"],
                    format!("{prefix}[REDACTED]{suffix}"),
                    "{text}"
                );
            }
        }
    }

    #[test]
    fn identifying_codes_can_follow_an_inline_label_without_an_assignment() {
        for (prefix, code) in [
            ("Employee ID ", "EP-05742"),
            ("Customer account number ", "TG-031-448"),
            ("The biometric identifier of ", "BX-0000418"),
            ("**Bank Routing Number:** ", "012345678"),
            ("Health plan beneficiary number ", "1234 456 778 AB"),
            ("Tax ID ", "WX-4191"),
            ("License plate ", "JCS 3067"),
            ("National Insurance number: ", "QQ 12 34 56 C"),
            ("Medical record no. ", "HXP-77415"),
            ("Account number: ", "7291 4820"),
            ("National ID: ", "415 875 60 19"),
            ("Patient record number ", "401-982"),
            ("Numéro d’adhérent : ", "XY-3195"),
            ("Extension: ", "8142"),
            ("NIF ", "01234567X"),
            ("身份证号：", "12345678901234567X"),
            ("SWIFT: ", "TESTGB0LXXX"),
            ("Blood group is ", "AB negative"),
            ("Occupation: ", "Technical Writer"),
        ] {
            let text = format!("🌍 {prefix}{code}. Delivery fee £15.");
            let result = respond(&text, vec![], &enhanced(), true).unwrap();
            assert!(
                !result["redactedText"].as_str().unwrap().contains(code)
                    && result["redactedText"]
                        .as_str()
                        .unwrap()
                        .ends_with("Delivery fee £15."),
                "{text} {result}"
            );
            let spans = respond(&text, vec![], &enhanced(), false).unwrap();
            let start = format!("🌍 {prefix}").encode_utf16().count();
            assert_eq!(spans[0]["startIndex"], start, "{text}");
            assert!(
                spans[0]["endIndex"].as_u64().unwrap() as usize
                    >= start + code.encode_utf16().count(),
                "{text}"
            );
        }
    }

    #[test]
    fn sensitive_columns_follow_markdown_header_without_hiding_business_data() {
        let text = "📚\r\n| Employee ID | Occupation | Pay band |\r\n|:---|---|---:|\r\n| A_8 | Tutor | B |\r\n| B_3 | IT advisor | B |\r\n\r\nLanguage | Service\n---|---\nDutch | Translation";
        let result = masked(text);
        assert!(result.ends_with("| [REDACTED] | [REDACTED] | B |\r\n| [REDACTED] | [REDACTED] | B |\r\n\r\nLanguage | Service\n---|---\nDutch | Translation"), "{result}");
        let prose = "Occupation | Location\nTutor | Berlin";
        assert!(masked(prose).ends_with("Tutor | Berlin"));
    }

    #[test]
    fn ocr_gaps_and_role_labels_keep_field_boundaries() {
        for (label, value) in [
            ("PAssP0rt N0. ", "EW241O82"),
            ("PayroIl lD  ", "AC-46813"),
            ("Date 0f birth: ", "12 / 08 / 1996"),
            ("Moblle: ", "07910 27O 349"),
            ("Re: ", "mari@exam\r\n ple.net"),
            ("Card number ", "4012 8888\n8888 1881"),
            ("Tenant ", "Jules O’Flynn"),
            ("Nombre completo ", "Héctor Ruiz"),
            ("Nom du client  ", "Éloïse de Lyon"),
            ("Cust0mer name ", "Aoife Mac Neil"),
            ("Emergency contact ", "Naya M. Wells"),
            ("Issued to ", "Noor Han"),
            ("Attendee: ", "Maëlle Dia"),
            ("Membre : ", "Yolande Martin"),
            ("À l’attention de ", "Hélène Kir"),
            ("Entregar a ", "Nicolás Peña"),
            ("Destino: ", "10 Calle Mayor, Puerto Nuevo"),
            ("Courier to ", "18 Willow Rise, Newton, NT2 3PQ"),
        ] {
            let text = format!("📝 {label}{value} | 8 units.");
            assert_eq!(
                masked(&text),
                format!("📝 {label}[REDACTED] | 8 units."),
                "{text}"
            );
        }
    }

    #[test]
    fn preserves_non_sensitive_business_text_without_a_personal_code() {
        for text in [
            "Employee ID is required to request a pass.",
            "The member number changed. Customer account number is missing.",
            "Product ID: XK-42, price £59.95.",
            "Call on 12 March. Phone number on file.",
            "Sign the medical record form by 04-07-2034.",
            "The payment total is 9100.45 USD.",
            "Ship 72 parcels to the dock in aisle 5.",
            "Storage: 64 GB, batch 2027-01-X, SKU S-3300.",
            "Do not place the password on a shared device.",
            "Employee Benefits Handbook",
            "Customer Support Services",
            "Mobile: online. Passport number required.",
            "Use code 401356 to apply a discount.",
            "Door code changes require approval.",
            "File extension: PDF. A password reset is mandatory.",
            "Login: disabled. Change your password on the sign-in screen.",
            "Terms are translated into Spanish. The service team employs a translator.",
            "Personal data must include the occupational title and gender of each patient.",
        ] {
            assert_eq!(masked(text), text);
        }
    }

    #[test]
    fn international_contact_and_credential_rules_do_not_require_model_support() {
        for (text, expected) in [
            (
                "💡 Reply to a.b [at] host [dot] org.",
                "💡 Reply to [REDACTED].",
            ),
            ("juno at example dot test", "[REDACTED]"),
            ("mail@site . org", "[REDACTED]"),
            ("☎ +44 20 7946 0302 ext. 892", "☎ [REDACTED]"),
            ("Tel: 020 7946 0932", "Tel: [REDACTED]"),
            ("Phone: ٠١٢٣٤٥٦٧٨٩", "Phone: [REDACTED]"),
            ("Mail to P.O. Box 813", "Mail to [REDACTED]"),
            ("Address: Lindenstraße 13A", "Address: [REDACTED]"),
            ("Signed by Maya Park", "Signed by [REDACTED]"),
            ("Name: Eva van der Berg", "Name: [REDACTED]"),
            (
                "Authorization: Bearer fake_value.1_test",
                "Authorization: Bearer [REDACTED]",
            ),
            ("refresh_token='fake value'", "refresh_token='[REDACTED]'"),
            ("API secret: value_7", "API secret: [REDACTED]"),
            (
                "-----BEGIN PRIVATE KEY-----\nexample\n-----END PRIVATE KEY-----\nOK",
                "[REDACTED]\nOK",
            ),
        ] {
            assert_eq!(masked(text), expected, "{text}");
        }
    }

    #[test]
    fn business_calendar_and_currency_keep_literal_overrides() {
        let business =
            Protection::from_request(&json!({"op":"pii", "piiProtection":"business"})).unwrap();
        for (prefix, kind, value, suffix, keep) in [
            ("Total: 96 ", "financial", "USD", "", true),
            ("Currency: ", "organization", "CHF", "", true),
            ("Shipping on ", "date_time", "Tuesday", ".", true),
            ("Delivery: ", "organization", "Saturday", ".", true),
            ("Diagnosis: ", "organization", "CHF", "", false),
            ("Currency: ", "organization", "CHF", "-892", false),
            ("Delivery: ", "person", "Saturday", ".", false),
            ("Delivery:\n", "organization", "Saturday", ".", false),
        ] {
            let forced = Protection::from_request(&json!({
                "op":"pii", "piiProtection":"business", "redactTerms":[value]
            }))
            .unwrap();
            let text = format!("{prefix}{value}{suffix}");
            for (policy, preserved) in [(&business, keep), (&enhanced(), false), (&forced, false)] {
                let row = Entity {
                    kind,
                    ..model(prefix.len() as i32, (prefix.len() + value.len()) as i32)
                };
                let result = respond(&text, vec![row], policy, true).unwrap();
                assert_eq!(result["redactions"], usize::from(!preserved), "{text}");
            }
        }
    }

    #[test]
    fn business_schedule_exception_is_opt_in_and_evidence_bound() {
        let business =
            Protection::from_request(&json!({"op":"pii", "piiProtection":"business"})).unwrap();
        for (prefix, value, retained) in [
            ("The warranty ends on ", "13 August 2030", true),
            ("Delivery window: ", "11:15 to 14:30 on 22 April 2030", true),
            ("Training dates: ", "3–9 May 2029", true),
            (
                "Estimated delivery ",
                "2031-05-08 between 07:00 and 09:30",
                true,
            ),
            ("Rent begins on ", "15 June", true),
            ("Shift starts at ", "10:25", true),
            ("Course dates: ", "2027-02-12 to 2027-02-14", true),
            ("Desk hours: ", "08:30–16:00", true),
            (
                "Workshop opens ",
                "07:15 and closes at 18:00 on 6 July",
                true,
            ),
            ("Offer expires in ", "15 minutes", true),
            ("Checkout: ", "09:30", true),
            ("Reference date: ", "2030/11/01", true),
            ("Patient updated: ", "2030/11/01", false),
            ("Passport valid for ", "28 days", false),
            ("Shipping window: ", "08:30–16:00 on 19 July", true),
            ("Payment of £74 on ", "12 April", true),
            ("Passed inspection at ", "08:45", true),
            ("Price increases from £10 to £12 on ", "1 May 2031", true),
            ("DOB: ", "13 August 2030", false),
            ("DOB / delivery date: ", "2002-07-09", false),
            ("D.O.B. / delivery date: ", "2002-07-09", false),
            ("Date of birth (delivery date: ", "2002-07-09", false),
            (
                "Patient's estimated delivery date is ",
                "17 January 2033",
                false,
            ),
            ("Patient release date: ", "2033-01-17", false),
            ("Inmate release date: ", "2033-01-17", false),
            ("Passport expiry / contract end date: ", "2033-01-17", false),
            ("Passport expires on ", "13 August 2030", false),
            ("Appointment at ", "08:45", false),
            ("Delivery window:\n", "08:45", false),
        ] {
            let text = format!("{prefix}{value}.");
            let from = prefix.encode_utf16().count() as i32;
            let to = from + value.encode_utf16().count() as i32;
            let scan = |kind, policy| {
                respond(
                    &text,
                    vec![Entity {
                        kind,
                        ..model(from, to)
                    }],
                    policy,
                    true,
                )
                .unwrap()["redactions"]
                    .clone()
            };
            assert_eq!(
                scan("date_time", &business),
                usize::from(!retained),
                "{text}"
            );
            assert_eq!(scan("person", &business), 1, "{text}");
            assert_eq!(scan("date_time", &enhanced()), 1, "{text}");
        }
    }

    #[test]
    fn rules_leave_common_nonidentifiers_alone() {
        for text in [
            "Delivery code: ZN-722. Patient\nID: test",
            "Title @ venue and +1234 OOOO",
            "contact\n@ example.org",
            "Date de départ : 6 mars 2031",
            "الاسم: ٣٥",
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
    fn invalid_entity_models_fail_closed_without_disclosing_the_path() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("private-path.bin");
        std::fs::write(&path, "not weights").unwrap();
        for op in [
            "pii",
            "pii.redact",
            "document.extract",
            "document.ingest",
            "document.fields",
        ] {
            let mut request = json!({"op":op,"piiEntityModelPath":path, "redactPII":true});
            if op.starts_with("pii") {
                request.as_object_mut().unwrap().remove("redactPII");
            }
            let Err(e) = Protection::from_request(&request) else {
                panic!("Invalid model ignored");
            };
            assert_eq!(e.to_string(), "Could not load local PII entity model");
        }
    }

    #[test]
    fn validates_policy_and_keeps_raw_detection_opt_in() {
        assert!(!Protection::from_request(&json!({"op":"pii"}))
            .unwrap()
            .needs_merge());
        assert!(enhanced().needs_merge());
        assert!(
            !Protection::from_request(&json!({"op":"pii.redact","piiProtection":"standard"}))
                .unwrap()
                .needs_merge()
        );
        for v in [
            json!({"op":"pii.redact","piiEntityMode":"highRecall"}),
            json!({"op":"pii","piiEntityMode":"unknown","piiEntityModelPath":"unused"}),
            json!({"op":"pii","piiEntityMode":null,"piiEntityModelPath":"unused"}),
            json!({"op":"document.extract","redactPII":false,"piiEntityMode":"balanced"}),
            json!({"op":"pii","piiEntityModelPath":null}),
            json!({"op":"pii.redact","piiEntityModelPath":" "}),
            json!({"op":"sentiment","piiEntityModelPath":"ignored"}),
            json!({"op":"document.extract","redactPII":false,"piiEntityModelPath":"ignored"}),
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
