//! A single time or site may appear on either edge of the event.
//! Remove it from both sides together, then require the same complete
//! relation as for an unqualified question. Never drop an unmatched scope.
use super::{actor, duration, guard, price, quantity, slots, transfer};

fn qualifier(s: &str) -> bool {
    let Some((prep, rest)) = s.split_once(' ') else {
        return false;
    };
    matches!(
        prep,
        "in" | "at" | "on" | "before" | "after" | "during" | "every" | "each"
    ) && !rest.contains([',', ';', ':', '?', '!'])
        && rest.split_whitespace().count() <= 5
        && rest.split_whitespace().all(|w| {
            !matches!(
                w,
                "and"
                    | "or"
                    | "but"
                    | "not"
                    | "only"
                    | "while"
                    | "that"
                    | "with"
                    | "to"
                    | "unless"
                    | "except"
                    | "as"
                    | "without"
                    | "by"
                    | "for"
                    | "from"
                    | "instead"
                    | "than"
                    | "of"
                    | "should"
                    | "can"
                    | "could"
                    | "will"
                    | "would"
                    | "might"
            )
        })
}

fn strip<'a>(text: &'a str, scope: &str) -> Option<&'a str> {
    text.strip_prefix(scope)
        .and_then(|s| s.strip_prefix(", "))
        .or_else(|| text.strip_suffix(scope)?.strip_suffix(' '))
}

fn parts<'a>(q: &'a str, s: &'a str) -> Option<(&'a str, &'a str)> {
    if let Some((prefix, body)) = q.split_once(", ") {
        return qualifier(prefix).then_some((body, strip(s, prefix)?));
    }
    if let Some((prefix, claim)) = s.split_once(", ") {
        return qualifier(prefix).then_some((strip(q, prefix)?, claim));
    }
    q.match_indices(' ').find_map(|(i, _)| {
        let scope = &q[i + 1..];
        if !qualifier(scope) {
            return None;
        }
        Some((&q[..i], strip(s, scope)?))
    })
}

pub(super) fn matches(q: &str, original: &str, lower: &str) -> bool {
    let s = lower.trim_end_matches(['.', '!']);
    let Some((body, claim)) = parts(q.trim_end_matches('?'), s) else {
        return false;
    };
    if body.contains(',')
        || claim.contains(',')
        || !guard::assertion(claim, false)
        || actor::incompatible(body, claim)
        || slots::incompatible(body, claim)
        || price::incompatible(body, claim)
        || duration::unsupported(body, claim)
        || quantity::reversed(body, claim)
    {
        return false;
    }
    // Slice only along boundaries in the original, preserving proper
    // names for the actor test. Some Unicode case mappings change width.
    let source = original.trim_end_matches(['.', '!']);
    let source = if s.starts_with(claim) {
        source.get(..claim.len()).unwrap_or_default()
    } else {
        source.split_once(", ").map_or("", |(_, rest)| rest)
    };
    if source.to_lowercase() != claim {
        return false;
    }
    slots::matches(body, source)
        || actor::matches(body, source)
        || quantity::matches(body, source)
        || duration::matches(body, source)
        || transfer::matches(body, source, claim)
        || price::matches(body, claim)
}
