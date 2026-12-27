//! Shared request validation and literal protections for text and document scans.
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
}

#[derive(Default)]
pub(crate) struct Protection {
    policy: Policy,
    terms: Vec<Regex>,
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
                        | "redactTerms"
                )
            }) {
                return Err(error("Unsupported pii.redact option"));
            }
        }
        let text = matches!(op, Some("pii" | "pii.redact"));
        let document =
            matches!(op, Some("document.extract" | "document.ingest")) && v["redactPII"] == true;
        if !text
            && !document
            && (v.get("piiProtection").is_some() || v.get("redactTerms").is_some())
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
                _ => {
                    return Err(error(
                        "Expected piiProtection standard, enhanced or contract",
                    ))
                }
            },
        };
        let mut protection = Self {
            policy,
            terms: vec![],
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

    pub(crate) fn has_rules(&self) -> bool {
        self.policy != Policy::Standard || !self.terms.is_empty()
    }

    pub(crate) fn scan(&self, text: &str, mut emit: impl FnMut(usize, usize, &'static str)) {
        if self.policy != Policy::Standard {
            super::scan(text, &mut emit);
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

    pub(crate) fn contract_dates(&self, text: &str) -> ContractDates {
        let mut dates = vec![];
        if self.policy == Policy::Contract {
            for captures in CONTRACT.captures_iter(text) {
                let date = captures.name("date").unwrap();
                // Do not preserve a date-like prefix of an identifier.
                if !text[date.end()..].starts_with(['-', '/', ':', '@']) {
                    dates.push(date.range());
                }
            }
        }
        ContractDates(dates)
    }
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

// Require explicit business context on the same line. A bare "expires on" can
// refer to a credit card, passport or driver's licence.
static CONTRACT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)\b(?:agreement|contract|lease)[ \t]+(?:expires|renews|starts|ends|(?:is[ \t]+)?effective|(?:expiry|expiration|renewal|start|end)[ \t]+date)(?:[ \t]+(?:on|is|from))?[ \t]*(?:[:=][ \t]*|[ \t]+)(?P<date>{YEAR}-(?:0[1-9]|1[0-2])-(?:0[1-9]|[12][0-9]|3[01])|{DAY}[ \t]+{MONTH}[ \t]+{YEAR}|{MONTH}[ \t]+{DAY},?[ \t]+{YEAR})\b"
    )).unwrap()
});

// Personal dates should still be covered if BERT misses all or part of the date.
pub(super) static BIRTH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r#"(?i)\b(?:dob|date[ _-]*of[ _-]*birth|birth[ _-]*date|born(?:[ \t]+on)?)["']?(?:[ \t]*[:=][ \t]*|[ \t]+(?:is[ \t]+)?)["']?({DAY}[ \t]+{MONTH}[ \t]+{YEAR}|{MONTH}[ \t]+{DAY},?[ \t]+{YEAR}|[0-9]{{1,4}}[-./][0-9]{{1,2}}[-./][0-9]{{1,4}}|[0-9]{{8}})\b"#
    )).unwrap()
});
