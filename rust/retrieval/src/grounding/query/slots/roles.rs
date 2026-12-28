//! Changes in voice and clause order that preserve the event. Compare
//! arguments in their roles; no bag-of-words fallback for these rewrites.
use super::{asserted, complement, detail, forms, same, split, Field};

fn article(text: &str) -> &str {
    text.strip_prefix("the ").unwrap_or(text)
}

// Distinguish a named agent from a deadline or an instrument after "by".
fn agent(text: &str) -> bool {
    !text.is_empty()
        && text.split_whitespace().count() <= 6
        && text.split_whitespace().all(|w| {
            w.chars()
                .all(|c| c.is_alphabetic() || matches!(c, '-' | '\'' | '’'))
                && !matches!(
                    w,
                    "after"
                        | "until"
                        | "before"
                        | "to"
                        | "by"
                        | "from"
                        | "if"
                        | "with"
                        | "when"
                        | "without"
                        | "as"
                        | "previously"
                        | "usually"
                        | "always"
                )
        })
}

// The named objects of "the institute's workshop" and "the workshop
// at the institute" can also appear as actor and object of "holds".
pub(super) fn hosted(kind: Field, body: &str, claim: &str) -> bool {
    let Some(request) = body
        .strip_prefix("is ")
        .or_else(|| body.strip_prefix("are "))
    else {
        return false;
    };
    let Some(event) = request
        .strip_suffix(" held")
        .or_else(|| request.strip_suffix(" hosted"))
    else {
        return false;
    };
    let Some((host, name)) = event
        .split_once("'s ")
        .or_else(|| event.split_once("’s "))
        .or_else(|| event.rsplit_once(" at ").map(|(name, host)| (host, name)))
    else {
        return false;
    };
    [
        "host",
        "hosts",
        "hold",
        "holds",
        "run",
        "runs",
        "organise",
        "organises",
        "organize",
        "organizes",
    ]
    .iter()
    .any(|v| {
        split(claim, v).is_some_and(|(a, tail)| {
            same(host, a)
                && complement(
                    kind,
                    "hold",
                    name,
                    tail.strip_prefix("its ").unwrap_or(tail),
                )
        })
    })
}

pub(super) fn passive_with_agent(kind: Field, request: &str, claim: &str, past: bool) -> bool {
    let Some((patient, who)) = request.rsplit_once(" by ") else {
        return false;
    };
    if !agent(who) {
        return false;
    }
    for (key, [_, _, part]) in forms() {
        let Some(obj) = patient.strip_suffix(&format!(" {part}")) else {
            continue;
        };
        if forms().filter(|(k, _)| *k == key).any(|(_, v)| {
            asserted(claim, v, past)
                .is_some_and(|(actor, tail)| same(who, actor) && complement(kind, key, obj, tail))
        }) {
            return true;
        }
    }
    false
}

pub(super) fn active_to_passive(
    kind: Field,
    action: &str,
    subject: &str,
    object: &str,
    claim: &str,
    past: bool,
) -> bool {
    if object.is_empty() || !agent(subject) {
        return false;
    }
    let aux = if past { ["was", "were"] } else { ["is", "are"] };
    let Some((patient, predicate)) = aux.iter().find_map(|a| split(claim, a)) else {
        return false;
    };
    if !same(patient, object) {
        return false;
    }
    forms()
        .filter(|(k, _)| *k == action)
        .any(|(_, [_, _, part])| {
            let Some(rest) = predicate
                .strip_prefix(part)
                .and_then(|s| s.strip_prefix(' '))
            else {
                return false;
            };
            if let Some(tail) = rest.strip_prefix("by ") {
                return tail.match_indices(' ').any(|(i, _)| {
                    same(&tail[..i], subject) && detail(kind, action, &tail[i + 1..])
                });
            }
            rest.rsplit_once(" by ")
                .is_some_and(|(value, actor)| same(actor, subject) && detail(kind, action, value))
        })
}

// Re-order a single complete qualifier. Never discard a condition
// or move it from one dependent clause to another.
pub(in crate::grounding::query) fn fronted(q: &str, prefix: &str) -> Option<String> {
    let (prep, context) = prefix.split_once(' ')?;
    if !matches!(
        prep,
        "at" | "in" | "on" | "before" | "after" | "during" | "for"
    ) {
        return None;
    }
    let target = format!(" {prefix}");
    if let Some(rest) = q.strip_suffix(&target) {
        return Some(rest.to_owned());
    }
    let (left, right) = q.split_once(&target)?;
    if !right.starts_with(' ')
        || article(context).is_empty()
        || ![
            " before ", " after ", " during ", " on ", " at ", " in ", " for ",
        ]
        .iter()
        .any(|p| right.starts_with(p))
    {
        return None;
    }
    Some(format!("{left}{right}"))
}

// The verb need not be in the synonym inventory if it is repeated
// with ordinary inflection. Bind an explicit subject before considering
// each boundary. Never drop a modal, a qualifier or part of the object.
pub(super) fn regular(kind: Field, aux: &str, request: &str, claim: &str) -> bool {
    if aux == "should" {
        return false;
    }
    for (i, _) in request.match_indices(' ').take(6) {
        let subject = &request[..i];
        if !agent(subject) {
            continue;
        }
        let task = &request[i + 1..];
        let (verb, object) = task.split_once(' ').unwrap_or((task, ""));
        if verb.len() < 3
            || !verb.chars().all(char::is_alphabetic)
            || matches!(
                verb,
                "have"
                    | "get"
                    | "need"
                    | "want"
                    | "plan"
                    | "like"
                    | "seem"
                    | "mean"
                    | "say"
                    | "think"
                    | "ask"
                    | "appear"
                    | "intend"
                    | "expect"
                    | "know"
                    | "believe"
                    | "report"
                    | "promise"
                    | "leave"
                    | "depart"
            )
        {
            continue;
        }
        let passive = if aux == "did" {
            ["was", "were"]
        } else {
            ["is", "are"]
        };
        if !object.is_empty()
            && passive.iter().any(|v| {
                let Some((patient, rest)) = split(claim, v) else {
                    return false;
                };
                let Some((part, tail)) = rest.split_once(" by ") else {
                    return false;
                };
                same(patient, object)
                    && part.ends_with("ed")
                    && super::inflected(verb, part, true)
                    && tail.match_indices(' ').any(|(i, _)| {
                        same(subject, &tail[..i]) && detail(kind, verb, &tail[i + 1..])
                    })
            })
        {
            return true;
        }
        for (j, _) in claim.match_indices(' ').take(6) {
            if !same(subject, &claim[..j]) {
                continue;
            }
            let Some((predicate, tail)) = claim[j + 1..].split_once(' ') else {
                continue;
            };
            if super::inflected(verb, predicate, aux == "did")
                && complement(kind, verb, object, tail)
            {
                return true;
            }
        }
    }
    false
}

// Extend voice changes to regular verbs absent from the synonym
// inventory. A named by-phrase and the entire patient are mandatory.
pub(super) fn regular_passive(kind: Field, request: &str, claim: &str, past: bool) -> bool {
    let Some((event, who)) = request.rsplit_once(" by ") else {
        return false;
    };
    let Some((item, part)) = event.rsplit_once(' ') else {
        return false;
    };
    if !part.ends_with("ed") || !agent(who) {
        return false;
    }
    claim.match_indices(' ').take(6).any(|(i, _)| {
        if !same(who, &claim[..i]) {
            return false;
        }
        let Some((predicate, tail)) = claim[i + 1..].split_once(' ') else {
            return false;
        };
        let matches = if past {
            predicate == part
        } else {
            [
                Some(predicate),
                predicate.strip_suffix('s'),
                predicate.strip_suffix("es"),
            ]
            .into_iter()
            .flatten()
            .any(|base| base.len() >= 3 && super::inflected(base, part, true))
        };
        matches && complement(kind, part, item, tail)
    })
}
