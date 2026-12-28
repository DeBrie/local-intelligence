//! Guard the older unordered evidence path against argument reversals.
//! A word present in a reason, reported event or relative time anchor
//! need not describe the event the user is asking about.
use super::{keywords, slots, Detail, Question};

pub(super) fn incompatible(query: &Question, q: &str, sentence: &str) -> bool {
    let q = if query.question.is_empty() {
        q.trim_end_matches('?')
    } else {
        &query.question
    };
    let s = sentence.trim_end_matches(['.', '!']);
    // Strip a leading adjunct for role checks only. It remains a
    // required constraint when evaluating the complete assertion.
    let (context, q) = q.split_once(", ").unwrap_or(("", q));
    let explicit_reason = context
        .strip_prefix("because ")
        .is_some_and(|reason| s.ends_with(&format!(" because {reason}")));
    if !explicit_reason
        && matches!(
            query.kind,
            Detail::Place
                | Detail::Person
                | Detail::Time
                | Detail::Clock
                | Detail::Count
                | Detail::Color
                | Detail::Size
        )
    {
        if let Some((main, dependent)) = [
            " so ",
            " because ",
            " in order to ",
            " to avoid ",
            " to prevent ",
        ]
        .iter()
        .filter_map(|p| s.split_once(p))
        .min_by_key(|(main, _)| main.len())
        {
            let rest = keywords(dependent);
            let main = keywords(main);
            if query
                .required
                .intersection(&rest)
                .any(|word| !main.contains(word))
            {
                return true;
            }
        }
    }
    if reversed(q, s) {
        return true;
    }
    if let Some(body) = q.strip_prefix("who ").or_else(|| q.strip_prefix("whom ")) {
        if let Some((aux, task)) = body.split_once(' ') {
            // For a subject question the stated actor cannot be
            // moved into the requested object or recipient position.
            if !matches!(
                aux,
                "did"
                    | "do"
                    | "does"
                    | "is"
                    | "was"
                    | "are"
                    | "were"
                    | "can"
                    | "should"
                    | "must"
                    | "will"
            ) {
                let clause = s.split_once(", ").map_or(s, |(_, c)| c);
                if let Some((agent, _)) = slots::split(clause, aux) {
                    if agent.split_whitespace().count() <= 5
                        && !agent.contains(" by ")
                        && (slots::same(task, agent)
                            || task.starts_with(&format!("{agent} "))
                            || format!(" {task} ").contains(&format!(" to {agent} ")))
                    {
                        return true;
                    }
                }
            }
            if matches!(aux, "do" | "does" | "did")
                && !task.starts_with("i ")
                && !task.starts_with("we ")
            {
                // The interrogative is the object. The named actor must
                // perform the verb, not be its patient or its recipient.
                return !direct_object(aux, task, s);
            }
        }
    }
    if let Some(result) = effect(q, s) {
        return !result;
    }
    // A participle inside a noun phrase ("a cracked window")
    // does not assert who or what caused that state.
    if let Some((verb, _)) = q
        .strip_prefix("what ")
        .and_then(|body| body.split_once(' '))
    {
        if verb.ends_with("ed")
            && s.split_once(' ').is_some_and(|(article, tail)| {
                matches!(article, "a" | "an" | "the")
                    && tail.split_whitespace().next() == Some(verb)
            })
        {
            return true;
        }
    }
    if q.starts_with("how long before ") || q.starts_with("how long after ") {
        if let Some((_, task)) = q.split_once(" did ").or_else(|| q.split_once(" does ")) {
            let predicate = |words: &str| {
                words.split_whitespace().find_map(|word| match word {
                    "start" | "starts" | "started" | "begin" | "begins" | "began" => Some(true),
                    "complete" | "completes" | "completed" | "finish" | "finishes" | "finished"
                    | "end" | "ends" | "ended" => Some(false),
                    _ => None,
                })
            };
            let main = s
                .split_once(" before ")
                .or_else(|| s.split_once(" after "))
                .map_or(s, |(m, _)| m);
            if let Some(v) = predicate(task) {
                return predicate(main) != Some(v);
            }
        }
    }
    false
}

fn direct_object(aux: &str, task: &str, s: &str) -> bool {
    for (i, _) in task.match_indices(' ').take(6) {
        let (actor, rest) = task.split_at(i);
        let verb = rest.split_whitespace().next().unwrap_or("");
        if verb.len() < 3 || !verb.chars().all(char::is_alphabetic) {
            continue;
        }
        let Some(assertion) = s
            .match_indices(' ')
            .take(6)
            .find_map(|(i, _)| slots::same(actor, &s[..i]).then_some(&s[i + 1..]))
        else {
            continue;
        };
        let Some((predicate, _)) = assertion.split_once(' ') else {
            continue;
        };
        if slots::inflected(verb, predicate, aux == "did") {
            return true;
        }
    }
    false
}

// For a causal question the unknown is the cause. Match the entire
// effect, including any time or place, on the other side of the verb.
pub(super) fn effect(q: &str, s: &str) -> Option<bool> {
    let body = q.strip_prefix("what ")?;
    for predicates in [
        &["caused", "prompted", "triggered", "led to"][..],
        &["delayed", "postponed", "held up"][..],
        &["blocked", "obstructed"][..],
        &["prevented", "stopped"][..],
    ] {
        let Some(event) = predicates
            .iter()
            .find_map(|v| body.strip_prefix(v)?.strip_prefix(' '))
        else {
            continue;
        };
        if s.contains([',', ';', ':'])
            || s.split_whitespace().any(|w| {
                matches!(
                    w,
                    "said"
                        | "says"
                        | "claims"
                        | "reported"
                        | "thinks"
                        | "only"
                        | "usually"
                        | "that"
                        | "which"
                        | "who"
                        | "and"
                        | "or"
                        | "can"
                        | "could"
                        | "would"
                        | "has"
                        | "had"
                        | "have"
                        | "was"
                        | "were"
                        | "is"
                        | "are"
                        | "may"
                        | "must"
                )
            })
        {
            return Some(false);
        }
        return Some(predicates.iter().any(|v| {
            slots::split(s, v).is_some_and(|(cause, result)| {
                !matches!(
                    cause,
                    "it" | "this"
                        | "that"
                        | "something"
                        | "someone"
                        | "they"
                        | "nothing"
                        | "he"
                        | "she"
                ) && !cause.contains(" to ")
                    && slots::same(event, result)
            })
        }));
    }
    None
}

// Look for a shared verb in finite position. In an active request the
// actor precedes it, even if both participants also occur in the quote.
// Do not let a word in a later prepositional phrase fill the subject.
fn reversed(q: &str, s: &str) -> bool {
    let Some((aux, request)) = [
        "when ",
        "where ",
        "why ",
        "how ",
        "how often ",
        "what time ",
        "what ",
        "which day ",
    ]
    .iter()
    .find_map(|wh| q.strip_prefix(wh)?.split_once(' ')) else {
        return false;
    };
    if !matches!(aux, "did" | "do" | "does")
        || request.starts_with("i ")
        || request.starts_with("we ")
    {
        return false;
    }
    let clause = s.split_once(", ").map_or(s, |(_, clause)| clause);
    // A by-phrase can identify the right actor at the wrong time.
    if let Some((passive, _)) = clause.split_once(" by ") {
        let mut words = passive.split_whitespace().rev();
        if let (Some(part), Some(copula)) = (words.next(), words.next()) {
            if (matches!(copula, "was" | "were") && aux != "did"
                || matches!(copula, "is" | "are") && aux == "did")
                && request
                    .split_whitespace()
                    .any(|v| slots::inflected(v, part, true))
            {
                return true;
            }
        }
    }
    for (i, _) in request.match_indices(' ').take(6) {
        let actor = &request[..i];
        let Some((base, object)) = request[i + 1..].split_once(' ') else {
            continue;
        };
        if matches!(actor, "the" | "an" | "a")
            || base.len() < 3
            || matches!(
                base,
                "the"
                    | "and"
                    | "for"
                    | "from"
                    | "into"
                    | "that"
                    | "this"
                    | "with"
                    | "before"
                    | "after"
                    | "who"
                    | "every"
                    | "their"
                    | "its"
                    | "our"
            )
        {
            continue;
        }
        for (j, _) in clause.match_indices(' ').take(6) {
            let subject = &clause[..j];
            let Some((verb, rest)) = clause[j + 1..].split_once(' ') else {
                continue;
            };
            if actor == subject || slots::same(actor, subject) {
                if slots::inflected(base, verb, aux == "did") {
                    // A noun in the subject may be unchanged in both
                    // strings. It cannot validate any subsequent verb.
                    if base != verb {
                        return false;
                    }
                    continue;
                }
                if base != verb && slots::inflected(base, verb, aux != "did") {
                    return true;
                }
                continue;
            }
            if !slots::inflected(base, verb, aux == "did") {
                continue;
            }
            if matches!(subject, "the" | "a" | "an")
                || subject.ends_with(" was")
                || subject.ends_with(" were")
                || subject.ends_with(" is")
                || subject.ends_with(" are")
            {
                continue;
            }
            let mentions = |text: &str, name: &str| {
                format!(" {} ", text.replace("’s", "").replace("'s", ""))
                    .contains(&format!(" {} ", name.strip_prefix("the ").unwrap_or(name)))
            };
            if mentions(rest, actor) && mentions(object, subject) && !object.starts_with("at ") {
                return true;
            }
        }
    }
    false
}
