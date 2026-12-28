//! An event noun can carry the same roles as its verb. Require both
//! arguments and a past assertion about the event itself. A planned
//! inspection or a report about an inspection cannot attest completion.
use super::{
    actor, duration,
    slots::{self, Field},
};

#[rustfmt::skip]
const EVENTS: &[(&str, &str, &str)] = &[
    ("approval", "approve", "approved"), ("rejection", "reject", "rejected"),
    ("inspection", "inspect", "inspected"), ("examination", "examine", "examined"),
    ("review", "review", "reviewed"), ("audit", "audit", "audited"),
    ("repair", "repair", "repaired"), ("restoration", "restore", "restored"),
    ("renovation", "renovate", "renovated"), ("installation", "install", "installed"),
    ("replacement", "replace", "replaced"), ("removal", "remove", "removed"),
    ("construction", "construct", "constructed"), ("construction", "build", "built"),
    ("demolition", "demolish", "demolished"), ("delivery", "deliver", "delivered"),
    ("purchase", "purchase", "purchased"), ("purchase", "buy", "bought"),
    ("selection", "select", "selected"), ("selection", "choose", "chose"),
    ("testing", "test", "tested"), ("extraction", "extract", "extracted"),
    ("translation", "translate", "translated"), ("evaluation", "evaluate", "evaluated"),
    ("discovery", "discover", "discovered"), ("acquisition", "acquire", "acquired"),
];

fn noun(s: &str) -> &str {
    ["a ", "an ", "the "]
        .into_iter()
        .find_map(|p| s.strip_prefix(p))
        .unwrap_or(s)
}

// "The inspectors' examination of X" or "the examination of X by Y".
// Never interpret a possessive on the object itself as an agent.
fn event(s: &str) -> Option<(&str, &str, &str)> {
    let (left, right) = s.split_once(" of ")?;
    if let Some((owner, name)) = left.rsplit_once(' ') {
        let agent = owner
            .strip_suffix("'s")
            .or_else(|| owner.strip_suffix("’s"))
            .or_else(|| owner.strip_suffix(['\'', '’']).filter(|a| a.ends_with('s')))?;
        return Some((name, agent, right));
    }
    let (item, agent) = right.rsplit_once(" by ")?;
    Some((left, agent, item))
}

pub(super) fn matches(question: &str, original: &str, lower: &str) -> bool {
    if !lower.contains(" of ") {
        return false;
    }
    let q = question.trim_end_matches('?');
    let s = lower.trim_end_matches(['.', '!']);
    const EXCLUDED: &str = "and or but only should would could can will must planned possible
        alleged rumored rumoured supposed potential requested expected attempted";
    if s.contains([',', ';', ':', '?'])
        || s.split_whitespace()
            .any(|w| EXCLUDED.split_whitespace().any(|x| x == w))
    {
        return false;
    }
    let Some((name, agent, item, predicate, value)) = [
        "took place",
        "was held",
        "occurred",
        "lasted",
        "took",
        "surprised",
        "prompted",
        "triggered",
        "caused",
        "led to",
    ]
    .into_iter()
    .find_map(|p| {
        let (subject, value) = slots::split(s, p)?;
        let (name, agent, item) = event(noun(subject))?;
        Some((name, agent, item, p, value))
    }) else {
        return false;
    };
    // An event embedded under a report or plan has a different
    // subject. A byline needs to identify the agent directly.
    if agent.split_whitespace().any(|w| {
        matches!(
            w,
            "about"
                | "for"
                | "of"
                | "with"
                | "in"
                | "concerning"
                | "regarding"
                | "that"
                | "under"
                | "without"
                | "against"
                | "before"
        )
    }) {
        return false;
    }
    let identified = actor::actor(agent, &original.replace("'s ", " ").replace("’s ", " "))
        || matches!(
            noun(agent),
            "builder"
                | "builders"
                | "museum"
                | "gallery"
                | "library"
                | "archive"
                | "foundation"
                | "laboratory"
        );
    if !identified || item.is_empty() {
        return false;
    }
    if predicate == "was held"
        && !slots::detail(Field::When, name, value)
        && !slots::detail(Field::Place, name, value)
    {
        return false;
    }
    let elapsed = matches!(predicate, "lasted" | "took");
    if elapsed && !duration::length(value, None) {
        return false;
    }
    EVENTS
        .iter()
        .filter(|(n, _, _)| *n == name)
        .any(|&(_, verb, past)| {
            if let Some(body) = q.strip_prefix("who ") {
                return body
                    .split_once(' ')
                    .is_some_and(|(v, x)| v == past && noun(x) == noun(item));
            }
            let (body, field) =
                if let Some(body) = q.strip_prefix("how long did ").filter(|_| elapsed) {
                    let Some((who, task)) = body.split_once(" take to ") else {
                        return false;
                    };
                    return noun(who) == noun(agent)
                        && task
                            .split_once(' ')
                            .is_some_and(|(v, x)| v == verb && noun(x) == noun(item));
                } else if let Some(body) = q.strip_prefix("when did ") {
                    (body, Field::When)
                } else if let Some(body) = q.strip_prefix("where did ") {
                    (body, Field::Place)
                } else {
                    return false;
                };
            matches!(predicate, "took place" | "was held" | "occurred")
                && slots::detail(field, verb, value)
                && slots::split(body, verb)
                    .is_some_and(|(who, x)| noun(who) == noun(agent) && noun(x) == noun(item))
        })
}

// When the verb appears as a noun, lexical overlap alone cannot say
// whether its owner performed the action, or when the action happened.
pub(super) fn requires_binding(q: &str, lower: &str) -> bool {
    let Some((wh, rest)) = q.split_once(' ') else {
        return false;
    };
    if !matches!(wh, "who" | "how" | "where" | "when" | "what") {
        return false;
    }
    lower.match_indices(" of ").any(|(i, _)| {
        let Some((owner, name)) = lower[..i].rsplit_once(' ') else {
            return false;
        };
        let owned = owner.ends_with(['\'', '’']) || owner.ends_with("'s") || owner.ends_with("’s");
        (owned || lower[i..].contains(" by "))
            && EVENTS.iter().any(|(n, base, past)| {
                *n == name
                    && rest
                        .split_whitespace()
                        .any(|v| v == *past || slots::inflected(base, v, false))
            })
    })
}
