//! Conservative, extractive answers. Ranking finds candidate chunks, then
//! each quote must independently cover the content words of the question.
mod aliases;
mod guard;
mod lexicon;
mod query;
mod values;
use crate::{Error, Result, RetrievalOptions};
pub(crate) use lexicon::evidence_keys;
use lexicon::{keywords, singular};
use query::Question;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use values::{amount, has_clock, has_number_or_time, is_number};

/// Detect an explicit redaction even if a scanner adds spaces or
/// substitutes fullwidth characters. Never quote the normalized text.
pub fn contains_mask(text: &str) -> bool {
    use unicode_normalization::UnicodeNormalization;
    let compact = text
        .nfkc()
        .filter(|c| {
            !c.is_whitespace() && !matches!(c, '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{feff}')
        })
        .collect::<String>();
    if compact.contains("***")
        || compact.contains("███")
        || compact.to_ascii_lowercase().contains("xxxx")
    {
        return true;
    }
    // A bracketed placeholder may be translated by the source application.
    // Treat unknown all-capital tags as withheld too, leaving short unit
    // abbreviations and numeric citations alone.
    for (open, close) in [('[', ']'), ('<', '>'), ('【', '】')] {
        for rest in compact.split(open).skip(1) {
            let Some((value, _)) = rest.split_once(close) else {
                continue;
            };
            if value.len() > 96 {
                continue;
            }
            let letters = value.chars().filter(|c| c.is_alphabetic());
            if (letters.clone().count() >= 4 && letters.clone().all(char::is_uppercase))
                || matches!(
                    value.to_lowercase().as_str(),
                    "removed"
                        | "withheld"
                        | "hidden"
                        | "omitted"
                        | "redacted"
                        | "deleted"
                        | "masked"
                        | "private"
                        | "confidential"
                        | "censored"
                        | "suppressed"
                        | "masqué"
                        | "masquée"
                        | "supprimé"
                        | "supprimée"
                        | "oculto"
                        | "oculta"
                        | "eliminado"
                        | "eliminada"
                        | "geschwärzt"
                        | "entfernt"
                        | "omissis"
                        | "非公開"
                        | "已隐藏"
                        | "已删除"
                        | "•••"
                        | "..."
                )
            {
                return true;
            }
        }
    }
    false
}

// Private shortlist budget, independent of the user-visible quote budget.
// Fetch one extra character to detect a possibly truncated final chunk.
const MAX_CHARS: usize = 2 * 1024 * 1024;
const MAX_PASSAGES: usize = 32;

/// Shared by the SQLite-only dispatcher and the SDK cross-encoder path.
/// The inner request has no answerMode, so the ranking stage runs exactly once.
pub struct StrictQuery {
    request: Value,
    options: RetrievalOptions,
    rewritten: bool,
}

impl StrictQuery {
    pub fn parse(request: &Value) -> Result<Option<Self>> {
        let Some(mode) = request.get("answerMode") else {
            if request.get("questionAliases").is_some() {
                return Err(Error::Invalid("questionAliases requires strict answers"));
            }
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
        let mut rewritten = false;
        if let Some(config) = fields.remove("questionAliases") {
            let question = fields
                .get("question")
                .and_then(Value::as_str)
                .ok_or(Error::Invalid("Expected a question"))?;
            if let Some(canonical) = aliases::resolve(question, &config)? {
                fields.insert("question".into(), Value::String(canonical));
                rewritten = true;
            }
        }
        if options.limit > 0 && options.max_context_chars > 0 {
            // Search beyond a heading or unrelated high-scoring first hit.
            // Bound the number of sources processed after retrieval.
            let depth = (4 * options.limit).clamp(12, MAX_PASSAGES);
            request["limit"] = json!(depth);
            request["maxContextChars"] = json!(MAX_CHARS + 1);
        }
        Ok(Some(Self {
            request,
            options,
            rewritten,
        }))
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
            .to_lowercase();
        let query = Question::parse(&question);
        let required = &query.required;
        let mut single_answer = query::Claims::default();
        let mut left = self.options.max_context_chars;
        let mut reason = if left == 0 {
            "context_too_small"
        } else {
            "insufficient_evidence"
        };
        let mut quotes = vec![];
        let mut sources = vec![];
        let mut seen = 0;
        let mut claims = BTreeMap::new();
        let mut ambiguity = Ambiguity::new(&question, required);
        if let Value::Array(candidates) = result["sources"].take() {
            'shortlist: for mut source in candidates {
                if required.is_empty() || self.options.limit == 0 {
                    break;
                }
                let Value::String(text) = source["text"].take() else {
                    continue;
                };
                seen += text.chars().count();
                if seen > MAX_CHARS {
                    break;
                }
                let mut selected = None;
                for sentence in sentences(&text) {
                    let lower = sentence.to_lowercase();
                    if query.incompatible(&question, &lower) {
                        continue;
                    }
                    let words = query.words_in(sentence);
                    let aligned = query.aligned(&question, sentence, &lower);
                    if (!aligned && !ambiguity.focus.is_subset(&words))
                        || sentence.ends_with(['?', '？'])
                    {
                        continue;
                    }
                    if contains_mask(sentence) {
                        reason = "masked";
                        continue;
                    }
                    // A terse affirmative or paraphrased charge can invalidate
                    // another quote even if it cannot itself supply a quote.
                    if ambiguity.disagrees(sentence) {
                        quotes.clear();
                        sources.clear();
                        reason = "insufficient_evidence";
                        break 'shortlist;
                    }
                    if !aligned && !required.is_subset(&words) {
                        continue;
                    }
                    // A matching heading or repetition of the question cannot
                    // supply an answer. Keep the whole sentence or skip it.
                    if sentence.ends_with(':')
                        || !aligned && (words.len() == required.len() || !query.detail(sentence))
                    {
                        continue;
                    }
                    // A conflicting claim can be in the same chunk, or below
                    // the display limit. Inspect the entire bounded shortlist.
                    if conflicts(sentence, required, &mut claims)
                        || query.conflicts(aligned, sentence, &mut single_answer)
                    {
                        quotes.clear();
                        sources.clear();
                        reason = "insufficient_evidence";
                        break 'shortlist;
                    }
                    if selected.is_some() || sources.len() == self.options.limit {
                        continue;
                    }
                    let size = sentence.chars().count();
                    if size > left {
                        reason = "context_too_small";
                        continue;
                    }
                    left -= size;
                    selected = Some(sentence);
                }
                if let Some(sentence) = selected {
                    quotes.push(format!("[{}] {sentence}", sources.len() + 1));
                    source["text"] = json!(sentence);
                    sources.push(source);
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
        if self.rewritten {
            result["grounding"]["matchedQuestion"] = self.request["question"].clone();
        }
        result
    }
}

struct Ambiguity {
    focus: BTreeSet<String>,
    price_query: bool,
    price: Option<String>,
    polarity: BTreeMap<String, bool>,
}

fn price_term(word: &str) -> bool {
    matches!(word, "cost" | "charge" | "price")
}

impl Ambiguity {
    fn new(question: &str, required: &BTreeSet<String>) -> Self {
        let mut focus = required.clone();
        if question.starts_with("how much ") || question.starts_with("what ") {
            focus.retain(|word| !price_term(word));
        }
        if focus.is_empty() {
            focus = required.clone();
        }
        Self {
            price_query: focus.len() != required.len(),
            focus,
            price: None,
            polarity: BTreeMap::new(),
        }
    }

    fn disagrees(&mut self, sentence: &str) -> bool {
        let text = sentence.to_lowercase();
        for clause in text
            .split(" and ")
            .flat_map(|s| s.split(" but "))
            .flat_map(|s| s.split(" while "))
            .flat_map(|s| s.split(", "))
        {
            let words = keywords(clause);
            if !self.focus.is_subset(&words) {
                continue;
            }
            if self.price_query && words.iter().any(|word| price_term(word)) {
                if let Some(amount) = amount(clause) {
                    if self
                        .price
                        .as_ref()
                        .is_some_and(|previous| previous != &amount)
                    {
                        return true;
                    }
                    self.price = Some(amount);
                }
            }
            // Retain word order, subjects and qualifiers. Normalize only
            // articles, auxiliary do, simple inflections and negation.
            let mut negative = false;
            let mut key = String::new();
            for token in clause.split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '’') {
                match token {
                    "" | "a" | "an" | "the" | "do" | "does" | "did" => continue,
                    "not" | "never" | "don't" | "doesn't" | "didn't" | "don’t" | "doesn’t"
                    | "didn’t" => {
                        negative = true;
                        continue;
                    }
                    _ => {}
                }
                key.push_str(singular(token));
                key.push(' ');
            }
            if self
                .polarity
                .insert(key, negative)
                .is_some_and(|prior| prior != negative)
            {
                return true;
            }
        }
        false
    }
}

// A narrow ambiguity check, not a semantic contradiction detector. Identical
// subjects assigning different values and otherwise identical claims with
// different numbers or polarity need review. Keep scope qualifiers intact.
fn conflicts(
    sentence: &str,
    required: &BTreeSet<String>,
    claims: &mut BTreeMap<String, String>,
) -> bool {
    let text = sentence.trim_end_matches(['.', ';', '!']).to_lowercase();
    for clause in text.split(" and ").flat_map(|part| part.split(" but ")) {
        if clause != text && !required.is_subset(&keywords(clause)) {
            continue;
        }
        let clause = ["a ", "an ", "the "]
            .into_iter()
            .find_map(|prefix| clause.strip_prefix(prefix))
            .unwrap_or(clause);
        let mut shape = Vec::new();
        let mut values = Vec::new();
        for word in clause.split_whitespace() {
            if matches!(word, "not" | "never") {
                values.push(word);
            } else if word.contains(|c: char| c.is_ascii_digit()) || is_number(word) {
                shape.push("#");
                values.push(word);
            } else {
                shape.push(word);
            }
        }
        let key = shape.join(" ");
        let value = values.join(" ");
        if let Some(previous) = claims.get(&key) {
            if previous != &value {
                return true;
            }
        } else {
            claims.insert(key, value);
        }
        if let Some((subject, value)) = clause
            .split_once(" is ")
            .or_else(|| clause.split_once(": "))
        {
            if required.is_subset(&keywords(subject)) {
                let key = format!("= {subject}");
                if let Some(previous) = claims.get(&key) {
                    if previous != value {
                        return true;
                    }
                } else {
                    claims.insert(key, value.to_owned());
                }
            }
        }
    }
    false
}

/// Split a passage into verbatim spans for strict evidence and search previews.
pub fn sentences(mut text: &str) -> impl Iterator<Item = &str> {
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
                    '\n' | '\r' if text[..i].trim_end_matches('\r').ends_with('-') => None,
                    '\n' | '\r' | ';' | '!' | '?' | '。' | '！' | '？' => Some(end),
                    // In "9 a.m. daily" the final period belongs to the
                    // time. Keep the rest of the claim in the citation.
                    '.' if text[end..].starts_with([' ', '\t'])
                        && text[end..]
                            .trim_start_matches([' ', '\t'])
                            .starts_with(char::is_lowercase)
                        && text[..end]
                            .split_whitespace()
                            .next_back()
                            .is_some_and(|word| {
                                word.eq_ignore_ascii_case("a.m.")
                                    || word.eq_ignore_ascii_case("p.m.")
                            }) =>
                    {
                        None
                    }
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
