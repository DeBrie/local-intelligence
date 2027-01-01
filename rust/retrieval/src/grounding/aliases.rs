//! Application-defined equivalences for strict queries. Only complete questions
//! with an explicitly allowed subject can change. Never rewrite source text.
use crate::{Error, Result};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule<'a> {
    #[serde(borrow)]
    canonical: &'a str,
    patterns: Vec<&'a str>,
    subjects: Vec<&'a str>,
}

const SLOT: &str = "{subject}";

fn key(text: &str) -> String {
    let trimmed = text.trim();
    trimmed
        .strip_suffix('?')
        .unwrap_or(trimmed)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn valid_template(s: &str) -> bool {
    let Some((left, right)) = s.split_once(SLOT) else {
        return false;
    };
    s.len() <= 256
        && !left.contains(['{', '}'])
        && !right.contains(['{', '}'])
        && (left.chars().any(char::is_alphabetic) || right.chars().any(char::is_alphabetic))
}

pub(super) fn resolve(question: &str, config: &Value) -> Result<Option<String>> {
    let invalid = Error::Invalid("Invalid strict questionAliases configuration");
    let rules = config
        .as_array()
        .filter(|v| (1..=32).contains(&v.len()))
        .ok_or(invalid)?;
    let mut matched = None;
    // Matching templates and names are bounded. Avoid copying arbitrarily
    // large input just to test whether an alias could apply.
    let query = (question.len() <= 4096).then(|| key(question));
    for value in rules {
        let rule = Rule::deserialize(value)?;
        if !valid_template(rule.canonical)
            || !(1..=16).contains(&rule.patterns.len())
            || !(1..=128).contains(&rule.subjects.len())
            || !rule.patterns.iter().all(|s| valid_template(s))
            || rule.subjects.iter().any(|s| {
                s.len() > 128
                    || !s.chars().any(char::is_alphanumeric)
                    || s.contains(['{', '}', '?'])
                    || s.chars().any(char::is_control)
            })
        {
            return Err(Error::Invalid("Invalid strict questionAliases rule"));
        }
        let Some(query) = &query else {
            continue;
        };
        for pattern in rule.patterns {
            let pattern = key(pattern);
            let Some((left, right)) = pattern.split_once(SLOT) else {
                return Err(Error::Invalid("Invalid question pattern"));
            };
            let Some(subject) = query.strip_prefix(left).and_then(|s| s.strip_suffix(right)) else {
                continue;
            };
            for name in &rule.subjects {
                if key(name) != subject {
                    continue;
                }
                let canonical = rule.canonical.replace(SLOT, name.trim());
                if matched.as_ref().is_some_and(|q| q != &canonical) {
                    return Err(Error::Invalid("Ambiguous strict questionAliases match"));
                }
                matched = Some(canonical);
            }
        }
    }
    Ok(matched)
}
