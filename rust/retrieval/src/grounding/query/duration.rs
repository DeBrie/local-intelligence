//! Match only complete, scoped duration statements. A unit mentioned in
//! the middle of an unrelated clause cannot supply an elapsed time.
use super::super::{is_number, singular};

fn split<'a>(text: &'a str, separators: &[&str]) -> Option<(&'a str, &'a str)> {
    separators.iter().find_map(|s| text.split_once(s))
}

fn same(left: &str, right: &str) -> bool {
    fn noun(text: &str) -> (&str, &str) {
        let text = ["the ", "a ", "an "]
            .iter()
            .find_map(|s| text.strip_prefix(s))
            .unwrap_or(text);
        let (modifier, head) = text.rsplit_once(' ').unwrap_or(("", text));
        let head = match head {
            "passes" => "pass",
            "buses" => "bus",
            _ => singular(head),
        };
        (modifier, head)
    }
    !left.is_empty() && noun(left) == noun(right)
}

#[rustfmt::skip]
const UNITS: &[&str] = &[
    "second", "minute", "hour", "day", "business day", "working day", "calendar day",
    "night", "week", "fortnight", "month", "year", "semester", "term",
];

pub(super) fn length(value: &str, requested: Option<&str>) -> bool {
    let Some((count, unit)) = value.split_once(' ') else {
        return false;
    };
    if !matches!(count, "a" | "an") && !is_number(count) {
        return false;
    }
    let unit = unit.strip_suffix('s').unwrap_or(unit);
    if !UNITS.contains(&unit) {
        return false;
    }
    // A fortnight directly names a period of two weeks. Do not infer
    // calendar days from business days or convert months into weeks.
    requested.is_none_or(|u| u == unit || u == "week" && unit == "fortnight")
}

fn supplier(left: &str, right: &str) -> bool {
    left.strip_prefix("the ").unwrap_or(left) == right.strip_prefix("the ").unwrap_or(right)
}

fn loan(body: &str, clause: &str, unit: Option<&str>) -> bool {
    let Some((who, item)) = split(body, &[" borrow ", " keep ", " check out "]) else {
        return false;
    };
    let (item, from) = item
        .split_once(" borrowed from ")
        .or_else(|| item.split_once(" from "))
        .map_or((item, None), |(i, s)| (i, Some(s)));
    let item = item
        .strip_prefix("a borrowed ")
        .or_else(|| item.strip_prefix("borrowed "))
        .unwrap_or(item);
    let Some((action, period)) = clause.rsplit_once(" for ") else {
        return false;
    };
    let period = period.strip_prefix("up to ").unwrap_or(period);
    if !length(period.strip_suffix(" at a time").unwrap_or(period), unit) {
        return false;
    }
    if let Some((source, object)) = split(action, &[" lends ", " lend ", " loans ", " loan "]) {
        let object = object.strip_prefix("out ").unwrap_or(object);
        let (object, target) = object
            .split_once(" to ")
            .map_or((object, None), |(i, t)| (i, Some(t)));
        // The supplier must actually be the subject, not a destination,
        // an attribution or the object of a separate reporting verb.
        return from.is_some_and(|s| supplier(s, source))
            && same(item, object)
            && target.map_or(matches!(who, "i" | "we" | "you"), |t| supplier(who, t));
    }
    if let Some((actor, object)) = split(
        action,
        &[
            " can borrow ",
            " may borrow ",
            " can check out ",
            " may check out ",
        ],
    ) {
        let (object, source) = object
            .split_once(" from ")
            .map_or((object, None), |(i, s)| (i, Some(s)));
        return (supplier(who, actor) || matches!(who, "i" | "we") && actor == "you")
            && same(item, object)
            && match (from, source) {
                (Some(a), Some(b)) => supplier(a, b),
                (None, None) => true,
                _ => false,
            };
    }
    false
}

// Split a present-tense verb only at word boundaries. The remaining
// subject and object must account for the entire clause.
fn predicate<'a>(text: &'a str, verbs: &[&str]) -> Option<(&'a str, &'a str)> {
    text.match_indices(' ').find_map(|(i, _)| {
        // In "the store keeps ..." the first noun cannot be the verb.
        if matches!(&text[..i], "the" | "a" | "an") {
            return None;
        }
        let (word, tail) = text[i + 1..].split_once(' ')?;
        verbs
            .contains(&word.strip_suffix('s').unwrap_or(word))
            .then_some((&text[..i], tail))
    })
}

fn elapsed(body: &str, clause: &str, unit: Option<&str>) -> bool {
    if let Some((actor, action)) = body.split_once(" take to ") {
        let Some((subject, rest)) = predicate(clause, &["take", "need", "require"]) else {
            return false;
        };
        return supplier(actor, subject)
            && rest.split_once(" to ").is_some_and(|(period, task)| {
                length(period, unit) && action == task && !task.is_empty()
            });
    }
    if let Some((actor, item)) = split(body, &[" keep ", " retain ", " store ", " hold "]) {
        let Some((subject, rest)) = predicate(clause, &["retain", "store", "keep", "hold"]) else {
            return false;
        };
        return supplier(actor, subject)
            && rest.rsplit_once(" for ").is_some_and(|(object, period)| {
                if !same(item, object) {
                    return false;
                }
                // An explicit storage location can follow the period.
                // Time qualifiers and extra conditions still fail.
                length(period, unit)
                    || period.split_once(" in ").is_some_and(|(duration, site)| {
                        length(duration, unit) && super::slots::physical(&format!("in {site}"))
                    })
            });
    }
    if let Some(subject) = body
        .strip_suffix(" last")
        .or_else(|| body.strip_suffix(" take"))
    {
        return predicate(clause, &["last", "take", "require"])
            .or_else(|| split(clause, &[" runs for ", " run for "]))
            .is_some_and(|(s, p)| same(subject, s) && length(p, unit));
    }
    false
}

fn validity(subject: &str, clause: &str, unit: Option<&str>) -> bool {
    split(clause, &[" is valid for ", " are valid for "])
        .is_some_and(|(item, p)| same(subject, item) && length(p, unit))
}

fn request(question: &str) -> Option<(&str, Option<&str>)> {
    let question = question.trim_end_matches('?');
    if let Some(body) = question
        .strip_prefix("how long ")
        .or_else(|| question.strip_prefix("how much time "))
    {
        return Some((body, None));
    }
    let (unit, body) = question.strip_prefix("how many ")?.split_once(' ')?;
    let unit = unit.strip_suffix('s').unwrap_or(unit);
    UNITS.contains(&unit).then_some((body, Some(unit)))
}

// A hypothetical duration or a duration for a more specific task cannot
// answer a general question, even if every query keyword is present.
pub(in crate::grounding) fn unsupported(question: &str, lower: &str) -> bool {
    let Some((body, _)) = request(question) else {
        return false;
    };
    if lower
        .split_whitespace()
        .any(|word| matches!(word, "might" | "could" | "would"))
    {
        return true;
    }
    body.split_once(" take to ").is_some_and(|(_, task)| {
        lower
            .trim_end_matches(['.', '!'])
            .split_once(" to ")
            .is_some_and(|(prefix, actual)| {
                predicate(prefix, &["take", "need", "require"])
                    .is_some_and(|(_, period)| length(period, None))
                    && task != actual
            })
    })
}

#[rustfmt::skip]
const CLAUSE_EXCLUSIONS: &[&str] = &[
    "or", "but", "except", "only", "instead", "without", "denies", "might", "could", "would",
    "usually",
];

pub(super) fn matches(question: &str, sentence: &str) -> bool {
    let Some((body, unit)) = request(question) else {
        return false;
    };
    let Some((aux, body)) = body.split_once(' ') else {
        return false;
    };
    let text = sentence.to_lowercase();
    let clause = text.trim_end_matches(['.', '!']);
    if clause.contains([',', ';', '?', ':'])
        || clause
            .split_whitespace()
            .any(|w| CLAUSE_EXCLUSIONS.contains(&w))
    {
        return false;
    }
    match aux {
        "does" | "do" => {
            if let Some(subject) = body
                .strip_suffix(" remain valid")
                .or_else(|| body.strip_suffix(" stay valid"))
            {
                validity(subject, clause, unit)
            } else {
                elapsed(body, clause, unit)
            }
        }
        "can" | "may" => {
            if let Some(product) = body
                .strip_suffix(" be used")
                .or_else(|| body.strip_suffix(" be used for"))
            {
                validity(product, clause, unit)
            } else {
                loan(body, clause, unit)
            }
        }
        "is" | "are" => {
            if let Some(subject) = body
                .strip_suffix(" good for")
                .or_else(|| body.strip_suffix(" valid"))
            {
                return validity(subject, clause, unit);
            }
            if let Some(product) = body
                .strip_suffix(" kept")
                .or_else(|| body.strip_suffix(" retained"))
            {
                split(
                    clause,
                    &[
                        " is deleted after ",
                        " are deleted after ",
                        " is retained for ",
                        " are retained for ",
                        " is kept for ",
                        " are kept for ",
                    ],
                )
                .is_some_and(|(item, p)| same(product, item) && length(p, unit))
            } else {
                split(clause, &[" lasts ", " last ", " runs for ", " run for "])
                    .is_some_and(|(item, p)| same(body, item) && length(p, unit))
            }
        }
        _ => false,
    }
}
