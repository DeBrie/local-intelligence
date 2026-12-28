//! Shared request validation and literal protections for text and document scans.
use super::learned::{Mode, Model};
use crate::{error, SdkError};
use regex::Regex;
use serde_json::Value;
use std::{ops::Range, sync::LazyLock};

#[derive(Default, Debug, PartialEq, Eq)]
enum Policy {
    #[default]
    Standard,
    Enhanced,
    Contract,
    Business,
}

#[derive(Default)]
pub(crate) struct Protection {
    policy: Policy,
    entity_model: Option<(std::sync::Arc<Model>, Mode)>,
    terms: Vec<Regex>,
    fields: Option<FieldRules>,
}

struct FieldRules {
    inline: Regex,
    #[cfg(feature = "documents")]
    standalone: Regex,
}

// Labels are data, never caller-provided regexes. Match unquoted values
// through the end of the line so spaces in a value cannot leak a suffix.
fn field_rule(labels: &Value) -> Result<FieldRules, SdkError> {
    let invalid =
        || error("redactFields requires 1-64 single-line field labels of at most 128 bytes each");
    let labels = labels
        .as_array()
        .filter(|v| (1..=64).contains(&v.len()))
        .ok_or_else(invalid)?;
    let mut alternatives = Vec::new();
    for label in labels {
        let label = label
            .as_str()
            .filter(|v| {
                v.len() <= 128
                    && v.chars().any(char::is_alphanumeric)
                    && !v.contains(['\r', '\n', '\0', ':', '=', '：', '＝', '"', '\''])
            })
            .ok_or_else(invalid)?;
        alternatives.push(
            label
                .split_whitespace()
                .map(regex::escape)
                .collect::<Vec<_>>()
                .join(r"[\p{Zs}\t]+"),
        );
    }
    let inline = Regex::new(&format!(
        r#"(?imR)(?:^|\b|[^\w])(?:{})["']?[\p{{Zs}}\t]*[:=：＝][\p{{Zs}}\t]*({}|[^\r\n]+)"#,
        alternatives.join("|"),
        super::QUOTED
    ))
    .map_err(|_| invalid())?;
    Ok(FieldRules {
        inline,
        #[cfg(feature = "documents")]
        standalone: Regex::new(&format!("(?i)^(?:{})$", alternatives.join("|")))
            .map_err(|_| invalid())?,
    })
}

impl Protection {
    pub(crate) fn from_request(v: &Value) -> Result<Self, SdkError> {
        let op = v["op"].as_str();
        if op == Some("pii.redact") {
            // Reject misspelled options. Never repeat field names or values in errors.
            let fields = v.as_object().ok_or_else(|| error("Expected PII request"))?;
            if fields.keys().any(|key| {
                !matches!(
                    key.as_str(),
                    "op" | "text"
                        | "modelRoot"
                        | "revision"
                        | "minConfidence"
                        | "acceleration"
                        | "intraOpNumThreads"
                        | "piiProtection"
                        | "piiEntityModelPath"
                        | "piiEntityMode"
                        | "redactTerms"
                        | "redactFields"
                )
            }) {
                return Err(error("Unsupported pii.redact option"));
            }
        }
        let text = matches!(op, Some("pii" | "pii.redact"));
        let document = matches!(
            op,
            Some("document.extract" | "document.fields" | "document.ingest")
        ) && v["redactPII"] == true;
        if !text
            && !document
            && [
                "piiProtection",
                "piiEntityModelPath",
                "piiEntityMode",
                "redactTerms",
                "redactFields",
            ]
            .iter()
            .any(|key| v.get(key).is_some())
        {
            return Err(error("PII options require detection or redaction"));
        }
        let policy = match v.get("piiProtection") {
            None if op == Some("pii.redact") => Policy::Enhanced,
            None => Policy::Standard,
            Some(p) => match p.as_str() {
                Some("standard") => Policy::Standard,
                Some("enhanced") => Policy::Enhanced,
                Some("contract") => Policy::Contract,
                Some("business") => Policy::Business,
                _ => {
                    return Err(error(
                        "Expected piiProtection standard, enhanced, contract or business",
                    ))
                }
            },
        };
        let mode = match v.get("piiEntityMode") {
            None => Mode::Balanced,
            Some(_) if v.get("piiEntityModelPath").is_none() => {
                return Err(error("piiEntityMode requires piiEntityModelPath"))
            }
            Some(value) => match value.as_str() {
                Some("balanced") => Mode::Balanced,
                Some("highRecall") => Mode::HighRecall,
                _ => return Err(error("Expected piiEntityMode balanced or highRecall")),
            },
        };
        let mut protection = Self {
            policy,
            entity_model: v
                .get("piiEntityModelPath")
                .map(|value| {
                    let path = value
                        .as_str()
                        .filter(|path| !path.trim().is_empty())
                        .ok_or_else(|| error("Expected a local piiEntityModelPath"))?;
                    Model::load(std::path::Path::new(path))
                        .map(|model| (model, mode))
                        .map_err(|_| error("Could not load local PII entity model"))
                })
                .transpose()?,
            terms: vec![],
            fields: v.get("redactFields").map(field_rule).transpose()?,
        };
        let Some(terms) = v.get("redactTerms") else {
            return Ok(protection);
        };
        let invalid =
            || error("redactTerms requires 1-64 nonblank literal terms of at most 128 bytes each");
        let terms = terms
            .as_array()
            .filter(|t| (1..=64).contains(&t.len()))
            .ok_or_else(invalid)?;
        for term in terms {
            let term = term
                .as_str()
                .filter(|s| s.len() <= 128 && !s.trim().is_empty())
                .ok_or_else(invalid)?;
            let pattern = term
                .split_whitespace()
                .map(regex::escape)
                .collect::<Vec<_>>()
                .join(r"\s+");
            let rule = regex::RegexBuilder::new(&pattern)
                .case_insensitive(true)
                .build()
                .map_err(|_| invalid())?;
            protection.terms.push(rule);
        }
        Ok(protection)
    }

    pub(crate) fn needs_merge(&self) -> bool {
        self.entity_model.is_some()
            || self.policy != Policy::Standard
            || !self.terms.is_empty()
            || self.fields.is_some()
    }

    pub(crate) fn scan_model(&self, text: &str, emit: impl FnMut(usize, usize, &'static str, f32)) {
        if let Some((model, mode)) = &self.entity_model {
            model.scan(text, *mode, emit);
        }
    }

    pub(crate) fn scan(&self, text: &str, mut emit: impl FnMut(usize, usize, &'static str)) {
        if self.policy != Policy::Standard {
            super::scan(text, &mut emit);
        }
        if let Some(fields) = &self.fields {
            super::scan_fields(text, "custom", &fields.inline, &mut emit);
        }
        if self.terms.is_empty() {
            return;
        }
        // Keep memory independent of how many terms overlap on adversarial input.
        let mut protected = vec![false; text.len()];
        for rule in &self.terms {
            let mut start = 0;
            while let Some(m) = rule.find_at(text, start) {
                protected[m.range()].fill(true);
                // Repeated and partially overlapping occurrences must not leak a suffix.
                start = m.start() + m.as_str().chars().next().unwrap().len_utf8();
            }
        }
        let mut start = None;
        for (i, flag) in protected.into_iter().chain([false]).enumerate() {
            if flag {
                start.get_or_insert(i);
            } else if let Some(from) = start.take() {
                emit(from, i, "custom");
            }
        }
    }

    /// HTML cells, Word paragraphs and OCR may put a label on a separate
    /// line. Only an entire label can bind the next line. Never cross a
    /// blank line, a page boundary, or a second line of possible values.
    #[cfg(feature = "documents")]
    pub(crate) fn scan_document_labels(&self, page: &str, spans: &mut Vec<(usize, usize)>) {
        static PRIVATE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(concat!(
                r"(?i)^(?:password|pass[ _-]?phrase|passcode|pin|otp|api[ _-]?key|",
                r"(?:access|refresh|auth)[ _-]?token|secret[ _-]?key|",
                r"(?:(?:full|first|last|customer|patient|employee) )?name|",
                r"(?:patient|national|employee|customer|member|tax) id|",
                r"passport number|ssn|date of birth|dob|account number|card number|cvv|cvc)$"
            ))
            .unwrap()
        });
        let enhanced = self.policy != Policy::Standard;
        if !enhanced && self.fields.is_none() {
            return;
        }
        let mut pending = false;
        let mut offset = 0;
        for line in page.split_inclusive('\n') {
            let value = line.trim();
            if pending && !value.is_empty() {
                let start = offset + line.len() - line.trim_start().len();
                spans.push((start, start + value.len()));
            }
            let label = value.trim_end_matches([':', '=', '：', '＝']).trim_end();
            pending = (enhanced && PRIVATE.is_match(label))
                || self
                    .fields
                    .as_ref()
                    .is_some_and(|rules| rules.standalone.is_match(label));
            offset += line.len();
        }
    }

    pub(crate) fn contract_dates(&self, text: &str) -> ContractDates {
        let mut dates = vec![];
        if matches!(self.policy, Policy::Contract | Policy::Business) {
            // Preserve the narrow exception for existing contract callers.
            let rules = if self.policy == Policy::Business {
                &[&*CONTRACT, &*SCHEDULE, &*DURATION][..]
            } else {
                &[&*CONTRACT][..]
            };
            for captures in rules.iter().flat_map(|regex| regex.captures_iter(text)) {
                let date = captures.name("date").unwrap();
                if sensitive_context(text, date.start(), date.end()) {
                    continue;
                }
                // Do not preserve a date-like prefix of an identifier.
                let suffix = &text[date.end()..];
                if !suffix.starts_with(['-', '/', ':', '@', '_'])
                    && !suffix
                        .strip_prefix('.')
                        .is_some_and(|s| s.starts_with(char::is_alphanumeric))
                {
                    dates.push(date.range());
                }
            }
            // contains() searches by end, even when a page mixes both patterns.
            dates.sort_unstable_by_key(|date| date.end);
        }
        ContractDates(dates)
    }

    /// Some model labels run over a weekday or currency. In business mode
    /// retain only complete fixed-vocabulary expressions in business context.
    /// Literal protections and independent high-recall rules still take priority.
    pub(crate) fn retain_model_span(
        &self,
        text: &str,
        dates: &ContractDates,
        kind: &str,
        start: usize,
        end: usize,
    ) -> bool {
        if !matches!(self.policy, Policy::Contract | Policy::Business) {
            return false;
        }
        if kind == "date_time" && dates.contains(start, end) {
            return true;
        }
        if self.policy != Policy::Business
            || !matches!(kind, "organization" | "financial" | "date_time")
            || end - start > 72
        {
            return false;
        }
        let prefix = &text[..start];
        let value = &text[start..end];
        let tail = &text[end..];
        if tail.starts_with(|c: char| c.is_alphanumeric() || "_-/@".contains(c)) {
            return false;
        }
        if sensitive_context(text, start, end) {
            return false;
        }
        // Limit context per match, including on long pages.
        let left = prefix.char_indices().rev().nth(48).map_or(0, |(i, _)| i);
        let context = &prefix[left..];
        match kind {
            "financial" | "organization" if CURRENCY.is_match(value) => {
                CURRENCY_CONTEXT.is_match(context)
            }
            "organization" | "date_time" if WEEKDAY.is_match(value) => {
                BUSINESS_CONTEXT.is_match(context)
            }
            _ => false,
        }
    }
}

// A business phrase can occur inside a sensitive field. "Delivery" and
// "release" are also medical events. Inspect a bounded clause on both sides,
// retaining the model's mask when either side signals a personal context.
fn sensitive_context(text: &str, start: usize, end: usize) -> bool {
    static SENSITIVE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i)\b(?:d\.?[o0]\.?b|birth(?:day|date)?|date[ _-]*[o0]f[ _-]*birth|born|naissance|nacimiento|geburtsdatum|",
            r"patient|medical|health|clinical|pregnan(?:t|cy)|maternal|obstetric|gestation|maternity|childbirth|hospital|",
            r"diagnosis|discharge|appointment|admission|deceased|death|inmate|prisoner|parole|custody|detention|",
            r"passport|visa|driver['’]?s? licen[cs]e|national id|ssn|social security|card|cvv|cvc|pin|password|passphrase)\b"
        )).unwrap()
    });
    let before = &text[..start];
    let after = &text[end..];
    let left = before.char_indices().rev().nth(160).map_or(0, |(i, _)| i);
    let right = after.char_indices().nth(96).map_or(after.len(), |(i, _)| i);
    // The next sentence can contain an independent private date. Only a
    // full stop immediately after the date followed by space ends its scope.
    // Splitting every dot would miss D.O.B. and decimal amounts.
    let boundary = ['\r', '\n', ';', '!', '?'];
    let clause = before[left..].rsplit(boundary).next().unwrap();
    let clause = clause
        .rsplit_once(". ")
        .filter(|(prior, _)| prior.ends_with(|c: char| c.is_ascii_digit()))
        .map_or(clause, |(_, current)| current);
    SENSITIVE.is_match(clause)
        || (!after.starts_with(". ")
            && SENSITIVE.is_match(after[..right].split(boundary).next().unwrap()))
}

pub(crate) struct ContractDates(Vec<Range<usize>>);

impl ContractDates {
    // Match in page bytes, including detections split by overlapping BERT windows.
    // Only the date_time label may be waived. Other PII and forced masks always win.
    pub(crate) fn contains(&self, start: usize, end: usize) -> bool {
        let index = self.0.partition_point(|r| r.end <= start);
        self.0
            .get(index)
            .is_some_and(|r| r.start <= start && end <= r.end)
    }
}

const MONTH: &str = r"(?:jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|jun(?:e)?|jul(?:y)?|aug(?:ust)?|sep(?:t(?:ember)?)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)";
const DAY: &str = r"(?:0?[1-9]|[12][0-9]|3[01])";
const YEAR: &str = r"(?:19|20|21)[0-9]{2}";

static CURRENCY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:gbp|eur|usd|cad|jpy|aud|nzd|inr|chf|euros?|dollars?|pounds?)$").unwrap()
});
static CURRENCY_CONTEXT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:\b(?:currency|moneda|devise)[ \t]*[:=][ \t]*|[0-9][ \t]+)$").unwrap()
});
static BUSINESS_CONTEXT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:\b(?:delivery|shipping|pickup|hours|closes?|opens?)[ \t]*[:=]?[ \t]*(?:on[ \t]+)?|\b(?:euros?|dollars?|pounds?)[ \t]+|(?:[€£$]|\.[a-z]{2,12})[ \t]+)$").unwrap()
});
static WEEKDAY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)^(?:(?:before|after|on|avant|après|le|les|antes del|después del|los|el)[ \t]+)?",
        r"(?:monday|tuesday|wednesday|thursday|friday|saturday|sunday|",
        r"lundi|mardi|mercredi|jeudi|vendredi|samedi|dimanche|lunes|martes|miércoles|jueves|viernes|sábado|domingo)s?$"
    )).unwrap()
});

// Require explicit business context on the same line. A bare "expires on" can
// refer to a credit card, passport or driver's licence.
static CONTRACT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)\b(?:agreement|contract|lease)[ \t]+(?:expires|renews|starts|ends|(?:is[ \t]+)?effective|(?:expiry|expiration|renewal|start|end)[ \t]+date)(?:[ \t]+(?:on|is|from))?[ \t]*(?:[:=][ \t]*|[ \t]+)(?P<date>{YEAR}-(?:0[1-9]|1[0-2])-(?:0[1-9]|[12][0-9]|3[01])|{DAY}[ \t]+{MONTH}[ \t]+{YEAR}|{MONTH}[ \t]+{DAY},?[ \t]+{YEAR})\b"
    )).unwrap()
});

// Relative validity intervals contain no absolute date or deadline. Keep
// the same sensitive-context and date_time-only restrictions as schedules.
static DURATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:expires in|valid for|changes every|(?:delivery|shipping) takes)[ \t]+(?P<date>[0-9]{1,4}[ \t]+(?:business |working )?(?:seconds?|minutes?|hours?|days?|weeks?))\b").unwrap()
});

// Only the opt-in business policy can retain schedules. Require named
// business events, never standalone birth, expiry, collection or appointment
// dates. Only the date/time expression itself can be retained.
static SCHEDULE: LazyLock<Regex> = LazyLock::new(|| {
    let clock = r"(?:[01]?\d|2[0-3]):[0-5]\d(?:[ \t]?[ap]m)?";
    let date = format!(
        r"(?:{YEAR}[/-](?:0[1-9]|1[0-2])[/-](?:0[1-9]|[12][0-9]|3[01])|{DAY}[ \t]*[/-][ \t]*(?:0?[1-9]|1[0-2])[ \t]*[/-][ \t]*{YEAR}|{DAY}(?:[–-]{DAY})?[ \t]+{MONTH}(?:[ \t]+{YEAR})?|{MONTH}[ \t]+{DAY},?[ \t]+{YEAR})"
    );
    let event = concat!(
        r"(?:warranty (?:begins|ends|expires)|(?:training|workshop|course|event) (?:dates?|takes place)|class (?:starts|ends)|",
        r"(?:estimated |scheduled )?(?:shipping|delivery)(?: (?:dates?|window|times?))?|(?:passed |failed )?inspection|",
        r"(?:rent|shift|term) (?:starts|begins|ends)|booking date|pr[i1l]nted|",
        r"(?:payment|refund|deposit|transfer|charge) (?:of )?[£$€][0-9.,]+|",
        r"(?:opening|business|office|desk|store|service) hours|shift|doors (?:open|close)|",
        r"(?:exhibition|show|workshop|sale|festival|event|gallery|library|shop|store|museum|office|registration) (?:opens|closes|ends|starts|begins)|",
        r"published|publication date|release date|updated|ref(?:erence|\.)? date|check[ -]?out|",
        r"(?:fee|price|rate) (?:rises|falls|changes|increases|decreases)",
        r"(?: from [£$€][0-9.,]+ to [£$€][0-9.,]+)?)"
    );
    Regex::new(&format!(
        r"(?i)\b{event}(?:[ \t]+(?:is|are|on|at|from))?[ \t]*(?:[:=][ \t]*|[ \t]+)(?P<date>{clock}(?:[ \t]*(?:to|–|-|and closes? at)[ \t]*{clock})?(?:[ \t]+on[ \t]+{date})?|{date}(?:[ \t]+(?:between[ \t]+{clock}[ \t]+and[ \t]+{clock}|(?:to|through|–)[ \t]+{date}))?)\b"
    )).unwrap()
});

// Personal dates should still be covered if BERT misses all or part of the date.
pub(super) static BIRTH: LazyLock<Regex> = LazyLock::new(|| {
    let label = concat!(
        r"(?:d\.?[o0]\.?b\.?|date de naissance|fecha de nacimiento|data de nascimento|",
        r"geburtsdatum|дата рождения|date[ _-]*(?:of|0f)[ _-]*birth|birth[ _-]*date|born(?:[ \t]+on)?)",
        r"(?:[ \t]*[/(][ \t]*delivery[ \t]+date)?"
    );
    let assignment = r#"["']?(?:[ \t]*[:：=][ \t]*|[ \t]+(?:(?:is|was|as|to|should be|(?:was |has been )?(?:recorded as|changed to|corrected to|updated to))[ \t]+)?)["']?"#;
    let day = format!(r"{DAY}(?:st|nd|rd|th)?");
    let gap = r"(?:[ \t]+|[ \t]*-[ \t]*)";
    let month = r"(?:de[ \t]+)?[\p{L}\p{M}]{3,12}\.?";
    let numeric = r"[0-9]{1,4}[ \t]*[-./][ \t]*[0-9]{1,2}[ \t]*[-./][ \t]*[0-9]{1,4}";
    // Include the time in ISO timestamps. A trailing T otherwise prevents
    // the word boundary after the date from matching at all.
    let time = r"(?:T[0-9]{2}:[0-9]{2}(?::[0-9]{2}(?:\.[0-9]+)?)?(?:Z|[+-][0-9]{2}:?[0-9]{2})?)?";
    Regex::new(&format!(
        r"(?i)\b{label}{assignment}({day}{gap}{month},?{gap}(?:de[ \t]+)?{YEAR}|{MONTH}\.?{gap}{day},?{gap}{YEAR}|{numeric}{time}|[0-9]{{8}})\b"
    )).unwrap()
});

#[cfg(test)]
mod fields_tests {
    use super::*;

    #[test]
    fn adjacent_fields_and_independent_dates_are_scanned() {
        let policy = Protection::from_request(&serde_json::json!({
            "op":"pii", "piiProtection":"contract", "redactFields":["tag"]
        }))
        .unwrap();
        let json = r#"{"note":"tag:","tag":"wind lantern"}"#;
        let mut spans = Vec::new();
        policy.scan(json, |a, b, _| spans.push(&json[a..b]));
        assert!(spans.contains(&"wind lantern"));
        let page = "DOB: 1992-03-21. Agreement expires on 30 June 2027";
        let dates = policy.contract_dates(page);
        assert!(dates.contains(page.find("30 June").unwrap(), page.len()));
        assert!(!dates.contains(5, 15));
    }

    #[test]
    fn custom_masks_follow_label_spacing_and_fullwidth_delimiters() {
        let policy = Protection::from_request(&serde_json::json!({
            "op":"pii", "redactFields":["Box code"]
        }))
        .unwrap();
        let source = "Box\u{a0}  Code： Grey-2\nBOX\tCODE ＝ Reef-4\nOther: visible";
        let mut hidden = vec![];
        policy.scan(source, |a, b, _| hidden.push(&source[a..b]));
        assert_eq!(hidden, ["Grey-2", "Reef-4"]);
    }
}

#[cfg(test)]
mod birth_tests {
    use super::*;

    #[test]
    fn complete_birth_dates_are_masked_without_model_support() {
        for preset in ["enhanced", "contract", "business"] {
            let policy = Protection::from_request(&serde_json::json!({
                "op":"pii.redact", "piiProtection":preset
            }))
            .unwrap();
            for (label, date) in [
                ("D.O.B. ", "09/12/1999"),
                ("DOB: ", "August 2nd, 2003"),
                ("Born on ", "13th May 1995"),
                ("DOB: ", "13-May-1995"),
                ("DOB: ", "13 May, 1995"),
                ("Date of birth (delivery date: ", "2001-08-04"),
                ("DOB / delivery date: ", "2001-08-04"),
                ("DOB ", "2000-01-03T01:02:03Z"),
                ("\"dateOfBirth\":\"", "1981-12-17T00:00:00.000+01:00"),
                ("Date 0f birth: ", "12 / 08 / 1996"),
                ("Fecha de nacimiento: ", "6 de marzo de 2004"),
            ] {
                let text = format!("📄 {label}{date} | Status: active");
                let mut hidden = vec![];
                policy.scan(&text, |a, b, _| hidden.push(&text[a..b]));
                // Birth fields and timestamps can independently match the same range.
                hidden.dedup();
                assert_eq!(hidden, [date], "{preset} {text}");
            }
        }
    }

    #[test]
    fn corrected_birth_dates_keep_the_entire_date_range() {
        for link in [
            "to",
            "recorded as",
            "should be",
            "was updated to",
            "has been corrected to",
        ] {
            let line =
                format!("Date of birth {link} 14 September 1987, reviewed on 12 October 2028");
            assert_eq!(
                super::BIRTH
                    .captures(&line)
                    .unwrap()
                    .get(1)
                    .unwrap()
                    .as_str(),
                "14 September 1987"
            );
        }
    }

    #[test]
    fn birth_labels_do_not_cross_lines_or_match_business_dates() {
        for text in [
            "DOB:\n13-May-1995",
            "DOB: unknown. Delivery date: 2001-08-04",
            "Delivery date: August 2nd, 2003",
            "Birth date required by 13 May, 1995",
        ] {
            assert!(!BIRTH.is_match(text), "{text}");
        }
    }
}
