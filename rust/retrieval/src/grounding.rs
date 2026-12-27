//! Conservative, extractive answers. Ranking finds candidate chunks, then
//! each quote must independently cover the content words of the question.
use crate::{rag::terms, Error, Result, RetrievalOptions};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeSet;

// Private shortlist budget, independent of the user-visible quote budget.
// Fetch one extra character to detect a possibly truncated final chunk.
const MAX_CHARS: usize = 2 * 1024 * 1024;
const MAX_PASSAGES: usize = 32;

/// Shared by the SQLite-only dispatcher and the SDK cross-encoder path.
/// The inner request has no answerMode, so the ranking stage runs exactly once.
pub struct StrictQuery {
    request: Value,
    options: RetrievalOptions,
}

impl StrictQuery {
    pub fn parse(request: &Value) -> Result<Option<Self>> {
        let Some(mode) = request.get("answerMode") else {
            return Ok(None);
        };
        if request["op"] != "rag.answer" || mode != "strict" {
            return Err(Error::Invalid("answerMode must be strict on rag.answer"));
        }
        let options = RetrievalOptions::deserialize(request)?;
        if options.limit > MAX_PASSAGES {
            return Err(Error::Invalid("Strict answers require limit <= 32"));
        }
        let mut request = request.clone();
        let fields = request.as_object_mut().unwrap();
        fields.remove("answerMode");
        if options.limit > 0 && options.max_context_chars > 0 {
            // Search beyond a heading or unrelated high-scoring first hit.
            // Bound the number of sources processed after retrieval.
            let depth = (4 * options.limit).clamp(12, MAX_PASSAGES);
            request["limit"] = json!(depth);
            request["maxContextChars"] = json!(MAX_CHARS + 1);
        }
        Ok(Some(Self { request, options }))
    }

    pub fn request(&self) -> &Value {
        &self.request
    }

    /// Keep the id, chunk number, metadata and scores of the original source.
    /// The text is narrowed to the exact span printed beside its citation.
    pub fn finish(self, mut result: Value) -> Value {
        let question = self.request["question"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        let required = keywords(question.strip_prefix("how long ").unwrap_or(&question));
        let mut left = self.options.max_context_chars;
        let mut reason = if left == 0 {
            "context_too_small"
        } else {
            "insufficient_evidence"
        };
        let mut quotes = vec![];
        let mut sources = vec![];
        let mut seen = 0;
        if let Value::Array(candidates) = result["sources"].take() {
            for mut source in candidates {
                if required.is_empty() || sources.len() == self.options.limit {
                    break;
                }
                let Value::String(text) = source["text"].take() else {
                    continue;
                };
                seen += text.chars().count();
                if seen > MAX_CHARS {
                    break;
                }
                for sentence in sentences(&text) {
                    let words = keywords(sentence);
                    if !required.is_subset(&words) || sentence.ends_with(['?', '？']) {
                        continue;
                    }
                    if sentence.to_ascii_lowercase().contains("[redacted]")
                        || sentence.contains("***")
                    {
                        reason = "masked";
                        continue;
                    }
                    // A matching heading or repetition of the question cannot
                    // supply an answer. Keep the whole sentence or skip it.
                    if words.len() == required.len()
                        || sentence.ends_with(':')
                        || !has_detail(&question, sentence)
                    {
                        continue;
                    }
                    let size = sentence.chars().count();
                    if size > left {
                        reason = "context_too_small";
                        continue;
                    }
                    left -= size;
                    quotes.push(format!("[{}] {sentence}", sources.len() + 1));
                    source["text"] = json!(sentence);
                    sources.push(source);
                    break;
                }
            }
        }
        if quotes.is_empty() {
            result["status"] = json!("no_match");
            result["answer"] = Value::Null;
        } else {
            result["status"] = json!("ok");
            result["answer"] = json!(quotes.join("\n"));
            reason = "supported";
        }
        result["sources"] = Value::Array(sources);
        result["grounding"] = json!({"reason":reason});
        result
    }
}

// A topical statement ("the store opens late") alone is weak evidence
// for a requested time or quantity. Prefer missing a paraphrase to
// presenting unrelated details. This checks textual cues, not entailment.
fn has_detail(question: &str, sentence: &str) -> bool {
    let text = sentence.to_ascii_lowercase();
    if [
        "not specified",
        "not stated",
        "not provided",
        "to be determined",
        "unknown",
    ]
    .iter()
    .any(|phrase| text.contains(phrase))
    {
        return false;
    }
    let when = question.starts_with("when ");
    let duration = question.starts_with("how long ");
    let quantity = question.starts_with("how much ") || question.starts_with("how many ");
    if !when && !duration && !quantity {
        return true;
    }
    let mut time = false;
    let mut unit = false;
    let mut number = false;
    for word in text.split(|c: char| !c.is_alphanumeric()) {
        match word {
            "monday" | "tuesday" | "wednesday" | "thursday" | "friday" | "saturday" | "sunday"
            | "weekend" | "weekends" | "weekday" | "weekdays" | "noon" | "midnight" | "am"
            | "pm" | "today" | "tomorrow" | "yesterday" | "daily" | "weekly" | "monthly"
            | "annually" | "january" | "february" | "march" | "april" | "may" | "june" | "july"
            | "august" | "september" | "october" | "november" | "december" => time = true,
            "second" | "seconds" | "minute" | "minutes" | "hour" | "hours" | "day" | "days"
            | "week" | "weeks" | "month" | "months" | "year" | "years" => unit = true,
            "zero" | "one" | "two" | "three" | "four" | "five" | "six" | "seven" | "eight"
            | "nine" | "ten" | "eleven" | "twelve" | "hundred" | "thousand" | "million" => {
                number = true
            }
            _ if !word.is_empty() && word.bytes().all(|c| c.is_ascii_digit()) => {
                number = true;
                time |= word.len() == 4;
            }
            _ => {}
        }
    }
    (quantity && number)
        || (when && (time || (number && text.contains(':'))))
        || ((duration || when) && number && unit)
}

fn keywords(text: &str) -> BTreeSet<String> {
    terms(text)
        .into_keys()
        .filter(|s| {
            !matches!(
                s.as_str(),
                "did" | "much" | "many" | "please" | "was" | "were"
            )
        })
        .map(|mut word| {
            // Handle common plurals and verb inflections without a dictionary.
            if word.len() > 3
                && word.bytes().all(|c| c.is_ascii_lowercase())
                && word.ends_with('s')
                && !word.ends_with("ss")
            {
                word.pop();
            }
            word
        })
        .collect()
}

fn sentences(mut text: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        text = text.trim_start();
        if text.is_empty() {
            return None;
        }
        let end = text
            .char_indices()
            .find_map(|(i, c)| {
                let end = i + c.len_utf8();
                match c {
                    '\n' | '\r' | ';' | '!' | '?' | '。' | '！' | '？' => Some(end),
                    // Keep decimal values, URLs and dotted identifiers intact.
                    '.' if text[end..].starts_with(char::is_whitespace) => Some(end),
                    _ => None,
                }
            })
            .unwrap_or(text.len());
        let (part, rest) = text.split_at(end);
        text = rest;
        Some(part.trim_end())
    })
}
