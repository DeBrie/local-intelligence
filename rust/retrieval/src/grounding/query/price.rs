//! Compare the parties, item and denominator of a single monetary claim.
//! Neither a nearby amount nor the mere presence of the same words can
//! distinguish a fee from a deposit, or a supplier from a customer.
use super::super::values::is_money;

#[rustfmt::skip]
const RATES: &[(&str, &str)] = &[
    ("hourly", "hour"), ("daily", "day"), ("nightly", "night"),
    ("weekly", "week"), ("monthly", "month"), ("annual", "year"), ("yearly", "year"),
];

fn after<'a>(text: &'a str, prefixes: &[&str]) -> Option<&'a str> {
    prefixes.iter().find_map(|p| text.strip_prefix(p))
}

fn noun(text: &str) -> &str {
    after(text, &["a ", "an ", "the "]).unwrap_or(text)
}

// Translate rate adverbs and prepositions only when they qualify the
// price. Never convert a monthly membership into a price per month.
fn rate(text: &str) -> (&str, &str) {
    for &(adjective, unit) in RATES {
        if text == adjective {
            return ("", unit);
        }
        if let Some(item) = text.strip_suffix(&format!(" {adjective}")) {
            return (item, unit);
        }
        for p in ["per ", "each ", "a ", "an ", "every ", "for one "] {
            let suffix = format!("{p}{unit}");
            if text == suffix {
                return ("", unit);
            }
            if let Some(item) = text.strip_suffix(&format!(" {suffix}")) {
                return (item, unit);
            }
            if let Some(item) = text.strip_prefix(&format!("{suffix} ")) {
                return (item, unit);
            }
        }
    }
    (text, "")
}

fn money(text: &str) -> bool {
    is_money(text)
        && !text.contains(['+', '-'])
        && !text
            .as_bytes()
            .windows(2)
            .any(|a| a[0].is_ascii_digit() && a[1] == b'e')
}

// Restrict each argument to a complete term. A currency amount can be
// one token ("£30") or two ("twenty pounds").
fn payment(text: &str) -> Option<(&str, &str)> {
    for i in std::iter::once(0).chain(text.match_indices(' ').map(|(i, _)| i + 1)) {
        let rest = &text[i..];
        for end in rest
            .match_indices(' ')
            .map(|(i, _)| i)
            .chain([rest.len()])
            .take(2)
        {
            if money(&rest[..end]) {
                return Some((text[..i].trim_end(), rest[end..].trim_start()));
            }
        }
    }
    None
}

fn deposit(q: &str, s: &str) -> bool {
    if let Some(item) = after(
        q,
        &[
            "what deposit do i need for ",
            "how much is the deposit for ",
        ],
    ) {
        return [
            " require a deposit of ",
            " requires a deposit of ",
            " require a refundable deposit of ",
            " requires a refundable deposit of ",
        ]
        .iter()
        .any(|sep| {
            s.split_once(sep)
                .is_some_and(|(obj, value)| noun(item) == noun(obj) && money(value))
        });
    }
    let Some(item) = after(
        q,
        &[
            "what deposit do i need to ",
            "how much do i have to put down to ",
            "how much must i put down to ",
            "how much must customers put down to ",
        ],
    )
    .and_then(|r| after(r, &["reserve ", "book "])) else {
        return false;
    };
    if let Some((obj, value)) = s.split_once(" booking requires a deposit of ") {
        return noun(item) == noun(obj) && money(value);
    }
    s.strip_prefix("a booking deposit of ")
        .and_then(|r| r.split_once(" secures "))
        .is_some_and(|(value, obj)| money(value) && noun(item) == noun(obj))
}

// Match an explicit operation on the named object. Keep "repair"
// distinct from "replace" even if the rest of both phrases is identical.
#[rustfmt::skip]
const SERVICES: &[(&str, &str, &str)] = &[
    ("fire", "fired", "firing"), ("clean", "cleaned", "cleaning"),
    ("repair", "repaired", "repairing"), ("replace", "replaced", "replacing"),
    ("print", "printed", "printing"), ("inspect", "inspected", "inspecting"),
    ("check", "checked", "checking"), ("deliver", "delivered", "delivering"),
    ("store", "stored", "storing"), ("store", "stored", "keeping"),
    ("rent", "rented", "renting"), ("rent", "rented", "hiring"),
    ("park", "parked", "parking"),
];

fn service(request: &str, task: &str, passive: bool) -> bool {
    let Some((verb, obj)) = task.split_once(' ') else {
        return false;
    };
    SERVICES.iter().any(|&(base, part, gerund)| {
        if base != verb {
            return false;
        }
        let item = if passive {
            request
                .strip_prefix("have ")
                .and_then(|p| p.strip_suffix(part))
                .and_then(|p| p.strip_suffix(' '))
        } else {
            request
                .strip_prefix(gerund)
                .and_then(|p| p.strip_prefix(' '))
        };
        item.is_some_and(|x| noun(x) == noun(obj))
    })
}

fn fee(q: &str, provider: &str, description: &str, unit: &str) -> bool {
    let Some((request, venue)) = q.rsplit_once(" at ") else {
        return false;
    };
    if noun(venue) != noun(provider) {
        return false;
    }
    if let Some(action) = after(
        request,
        &["what does it cost to ", "how much does it cost to "],
    ) {
        return unit.is_empty()
            && description
                .strip_prefix("to ")
                .is_some_and(|task| task == action || service(action, task, true));
    }
    let Some(body) = after(
        request,
        &["what is the ", "what's the ", "how much is the "],
    ) else {
        return false;
    };
    let (price, asked) = RATES
        .iter()
        .find_map(|(adj, u)| body.strip_prefix(&format!("{adj} ")).map(|p| (p, *u)))
        .unwrap_or((body, ""));
    if unit != asked {
        return false;
    }
    let Some(item) = after(
        price,
        &[
            "price of ",
            "price for ",
            "fee for ",
            "cost of ",
            "charge for ",
        ],
    ) else {
        return false;
    };
    description
        .strip_prefix("for ")
        .is_some_and(|obj| noun(obj) == noun(item))
        || description
            .strip_prefix("to ")
            .is_some_and(|task| service(item, task, false))
}

// Across the buyer and provider perspectives both parties must
// match, and the monetary field must still refer to the same item.
fn transaction(q: &str, s: &str) -> bool {
    let Some((what, provider, rest)) = ["charge", "pay", "refund"].into_iter().find_map(|v| {
        s.split_once(&format!(" {v}s "))
            .or_else(|| s.split_once(&format!(" {v} ")))
            .map(|(p, r)| (v, p, r))
    }) else {
        return false;
    };
    let Some((recipient, tail)) = payment(rest) else {
        return false;
    };
    let (description, unit) = rate(tail);
    if what == "charge"
        && matches!(
            recipient,
            "" | "a flat fee of" | "a fixed fee of" | "a flat"
        )
    {
        return fee(q, provider, description, unit);
    }
    if recipient.is_empty() || recipient.split_whitespace().count() > 5 {
        return false;
    }
    let Some(request) = after(
        q,
        &[
            "how much do ",
            "how much does ",
            "what do ",
            "what does ",
            "what fee do ",
            "what fee does ",
        ],
    ) else {
        return false;
    };
    let (request, asked) = rate(request);
    if asked != unit {
        return false;
    }
    let parties =
        |who: &str, venue: &str| noun(who) == noun(recipient) && noun(venue) == noun(provider);
    match what {
        "pay" => {
            !unit.is_empty()
                && description.is_empty()
                && request
                    .split_once(" earn from ")
                    .is_some_and(|(who, venue)| parties(who, venue))
        }
        "refund" => {
            let Some((who, rest)) = request.split_once(" get back from ") else {
                return false;
            };
            let Some((venue, item)) = rest.split_once(" for ") else {
                return false;
            };
            parties(who, venue)
                && description
                    .strip_prefix("for ")
                    .is_some_and(|obj| noun(item) == noun(obj))
        }
        "charge" => {
            let Some((who, rest)) = request.split_once(" pay for ") else {
                return false;
            };
            let Some((item, venue)) = rest
                .rsplit_once(" at ")
                .or_else(|| rest.rsplit_once(" to "))
            else {
                return false;
            };
            let item = after(item, &["each ", "one "]).unwrap_or(item);
            parties(who, venue)
                && ["per ", "for each ", "for "].iter().any(|p| {
                    description
                        .strip_prefix(p)
                        .is_some_and(|obj| noun(item) == noun(obj))
                })
        }
        _ => false,
    }
}

#[rustfmt::skip]
const EXCLUSIONS: &[&str] = &[
    "and", "or", "but", "only", "if", "when", "unless", "except", "could", "might", "would", "can",
    "should", "will", "may", "from", "about", "usually", "normally", "extra", "currently", "up",
    "than", "instead", "plus", "without", "reportedly", "apparently", "previously", "formerly",
    "roughly", "approximately", "additional", "estimated", "bonus", "voucher",
];

pub(super) fn matches(question: &str, lower: &str) -> bool {
    let q = question.trim_end_matches('?');
    if !q.starts_with("how much ") && !q.starts_with("what") {
        return false;
    }
    let s = lower.trim_end_matches(['.', '!']);
    if s.contains([',', ';', ':', '?']) || s.split_whitespace().any(|w| EXCLUSIONS.contains(&w)) {
        return false;
    }
    deposit(q, s) || transaction(q, s)
}

// Guard the shared keyword path too. A component amount cannot
// establish the whole charge or the whole salary.
pub(super) fn incompatible(question: &str, lower: &str) -> bool {
    let q = question.trim_end_matches('?');
    if !(q.starts_with("how much ") || q.starts_with("what ")) {
        return false;
    }
    if q.contains("deposit") {
        if let Some((_, rest)) = lower.split_once("deposit ") {
            if rest.contains(" includes ") || rest.starts_with("includes ") {
                return true;
            }
            if let Some(value) = rest.strip_prefix("of ") {
                if lower.contains(" requires ") || lower.contains(" require ") {
                    return !money(value.trim_end_matches(['.', '!']));
                }
            }
        }
    }
    if q.contains(" charge ")
        && !q.contains("deposit")
        && (lower.contains(" deposit of ") || lower.contains(" deposit for "))
    {
        return true;
    }
    q.contains(" pay ") && !q.contains("bonus") && lower.contains(" bonus of ")
}
