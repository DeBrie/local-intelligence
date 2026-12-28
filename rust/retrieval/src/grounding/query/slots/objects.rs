//! Questions about storage, supplies, instructions and reservations.
use super::{
    color, complement, detail, forms, is_number, phrase, plain_source, same, split, Field,
};

pub(super) fn location(body: &str, claim: &str) -> bool {
    if let Some((item, host)) = ["can i find ", "can we find ", "are ", "is "]
        .iter()
        .find_map(|p| body.strip_prefix(p)?.rsplit_once(" at "))
    {
        if ["stores", "store", "keeps", "keep"].iter().any(|v| {
            split(claim, v).is_some_and(|(agent, tail)| {
                same(host, agent) && complement(Field::Place, "store", item, tail)
            })
        }) {
            return true;
        }
    }
    let Some(item) = ["can i find ", "can we find ", "is ", "are "]
        .into_iter()
        .find_map(|p| body.strip_prefix(p))
    else {
        return false;
    };
    let item = item.strip_suffix(" located").unwrap_or(item);
    for verb in [
        "is kept",
        "are kept",
        "is stored",
        "are stored",
        "is located",
        "are located",
        "is",
        "are",
        "hangs",
        "hang",
        "sits",
        "sit",
        "stands",
        "stand",
    ] {
        if let Some((object, site)) = split(claim, verb) {
            if same(item, object) && detail(Field::Place, "store", site) {
                return true;
            }
        }
    }
    false
}

#[rustfmt::skip]
const CONTAINER_EXCLUSIONS: &[&str] = &[
    "of", "without", "with", "lacking", "near", "beside", "under", "behind", "by", "above",
    "below", "opposite", "in", "on", "at", "like", "containing", "outside", "inside", "wrong",
];

pub(super) fn container(query: &str, claim: &str) -> bool {
    let Some(request) = query
        .strip_prefix("what does ")
        .or_else(|| query.strip_prefix("what do "))
    else {
        return false;
    };
    let Some((actor, item)) = ["use to hold", "use to store", "use to keep"]
        .iter()
        .find_map(|p| split(request, p))
    else {
        return false;
    };
    ["store", "stores", "keep", "keeps"].iter().any(|verb| {
        let Some((agent, tail)) = split(claim, verb) else {
            return false;
        };
        let Some((object, container)) = split(tail, "in") else {
            return false;
        };
        same(actor, agent)
            && same(item, object)
            && matches!(
                container
                    .split_whitespace()
                    .last()
                    .unwrap_or("")
                    .trim_end_matches('s'),
                "bag"
                    | "container"
                    | "boxe"
                    | "box"
                    | "tray"
                    | "cupboard"
                    | "cabinet"
                    | "basket"
                    | "jar"
                    | "envelope"
                    | "bin"
                    | "drawer"
                    | "sack"
                    | "tin"
                    | "crate"
                    | "bottle"
                    | "case"
                    | "locker"
                    | "tub"
            )
            && container.split_whitespace().count() <= 4
            && !container
                .split_whitespace()
                .any(|w| CONTAINER_EXCLUSIONS.contains(&w))
    })
}

// Reverse buyer/seller and lender/borrower only with the same explicit
// provider, matching merchandise and an actual service point.
pub(super) fn service(query: &str, claim: &str) -> bool {
    let Some((kind, body)) = query.split_once(' ') else {
        return false;
    };
    let kind = match kind {
        "where" => Field::Place,
        "when" => Field::When,
        _ => return false,
    };
    let Some(body) = body
        .strip_prefix("can i ")
        .or_else(|| body.strip_prefix("can we "))
        .or_else(|| {
            body.strip_prefix("can visitors ")
                .filter(|s| s.starts_with("see ") || s.starts_with("view "))
        })
    else {
        return false;
    };
    let Some((request, rest)) = body.split_once(' ') else {
        return false;
    };
    let delivery = matches!(request, "take" | "bring" | "submit");
    let Some((item, provider)) = (if delivery {
        rest.rsplit_once(" to ")
    } else {
        rest.rsplit_once(" at ")
            .or_else(|| rest.rsplit_once(" from "))
    }) else {
        return false;
    };
    let action = match request {
        "see" | "view" => "show",
        "buy" | "purchase" => "sell",
        "borrow" => "lend",
        "rent" | "hire" => "rent",
        "take" | "bring" | "submit" => "accept",
        "get" | "obtain" => "issue",
        _ => return false,
    };
    forms()
        .filter(|(key, _)| *key == action)
        .any(|(_, [base, third, _])| {
            split(claim, base)
                .or_else(|| split(claim, third))
                .is_some_and(|(host, tail)| {
                    same(host, provider) && complement(kind, action, item, tail)
                })
        })
}

// "What colour bags does the team use to collect X?" asks about the
// implement, not X or the collector. Require all three roles.
pub(super) fn instrument(query: &str, claim: &str) -> bool {
    let Some(body) = query
        .strip_prefix("what colour ")
        .or_else(|| query.strip_prefix("what color "))
    else {
        return false;
    };
    let Some((tool, request)) = split(body, "does").or_else(|| split(body, "do")) else {
        return false;
    };
    let Some((actor, task)) = split(request, "use to") else {
        return false;
    };
    for (key, [base, _, _]) in forms() {
        let Some(item) = task.strip_prefix(base).and_then(|s| s.strip_prefix(' ')) else {
            continue;
        };
        for (_, [inf, third, _]) in forms().filter(|(k, _)| *k == key) {
            let Some((agent, rest)) = split(claim, inf).or_else(|| split(claim, third)) else {
                continue;
            };
            let Some((object, implement)) = split(rest, "in").or_else(|| split(rest, "with"))
            else {
                continue;
            };
            let implement = phrase(implement);
            if same(agent, actor)
                && same(object, item)
                && implement
                    .split_once(' ')
                    .is_some_and(|(c, noun)| color(c) && same(noun, tool))
            {
                return true;
            }
        }
    }
    false
}

#[rustfmt::skip]
const POSITION_WORDS: &[&str] = &[
    "front", "rear", "left", "right", "first", "last", "middle", "north", "south", "east", "west",
];

#[rustfmt::skip]
const NUMBERED_ITEMS: &[&str] = &[
    "seat", "row", "desk", "hall", "counter", "line", "lane", "platform", "room", "gate", "table",
    "court", "field", "track", "screen", "channel", "entrance", "door", "window", "locker", "box",
    "shelf", "drawer", "area",
];

// A specified choice needs a discriminator attached to the requested
// noun itself, and the entire purpose must be present in the same role.
pub(super) fn selection(query: &str, claim: &str) -> bool {
    let Some(body) = query.strip_prefix("which ") else {
        return false;
    };
    let Some((item, purpose)) = [
        "is set aside for",
        "are set aside for",
        "is reserved for",
        "are reserved for",
    ]
    .iter()
    .find_map(|p| split(body, p)) else {
        return false;
    };
    if !NUMBERED_ITEMS.contains(&item) {
        return false;
    }
    let Some((agent, choice)) = ["reserves", "reserve", "sets aside", "set aside"]
        .iter()
        .find_map(|p| split(claim, p))
    else {
        return false;
    };
    let Some((name, scope)) = split(choice, "for") else {
        return false;
    };
    if !plain_source(agent) || !same(scope, purpose) {
        return false;
    }
    let name = phrase(name);
    let Some((a, b)) = name.split_once(' ') else {
        return false;
    };
    a == item && (is_number(b) || b.len() == 1 && b.as_bytes()[0].is_ascii_alphabetic())
        || b == item && (color(a) || POSITION_WORDS.contains(&a))
}

#[rustfmt::skip]
const POSITION_ADJECTIVES: &[&str] = &[
    "top", "bottom", "middle", "shallow", "deep", "right", "left", "upper", "lower", "north",
    "south", "east", "west", "front", "back", "rear", "second", "first", "third", "last",
];

// Typed location questions retain their specific receptacle, e.g.
// a shelf in a cupboard does not answer which cupboard holds an item.
pub(super) fn stored(q: &str, claim: &str) -> bool {
    let (item, place) = if let Some(body) = q.strip_prefix("which ") {
        let Some((place, item)) = split(body, "contains").or_else(|| split(body, "holds")) else {
            return false;
        };
        (item, Some(place))
    } else if let Some(body) = q
        .strip_prefix("in which ")
        .or_else(|| q.strip_prefix("on which "))
    {
        let Some((place, rest)) = split(body, "are").or_else(|| split(body, "is")) else {
            return false;
        };
        let Some(item) = rest
            .strip_suffix(" kept")
            .or_else(|| rest.strip_suffix(" stored"))
        else {
            return false;
        };
        (item, Some(place))
    } else if let Some(item) = [
        "where can i find ",
        "where should i look for ",
        "where can we find ",
        "where are ",
        "where is ",
    ]
    .iter()
    .find_map(|s| q.strip_prefix(s))
    {
        (item, None)
    } else {
        return false;
    };
    let Some((actor, rest)) = ["keep", "keeps", "store", "stores"]
        .iter()
        .find_map(|v| split(claim, v))
    else {
        return false;
    };
    if !plain_source(actor) {
        return false;
    }
    rest.match_indices(' ').any(|(i, _)| {
        let site = &rest[i + 1..];
        if !same(item, &rest[..i]) || !detail(Field::Place, "store", site) {
            return false;
        }
        let Some(place) = place else { return true };
        let Some((prep, name)) = site.split_once(' ') else {
            return false;
        };
        let Some((modifier, noun)) = phrase(name)
            .split_once(' ')
            .map(|(m, n)| (m.to_string(), n.to_string()))
        else {
            return false;
        };
        matches!(prep, "in" | "on" | "inside")
            && noun == place
            && (color(&modifier) || POSITION_ADJECTIVES.contains(&modifier.as_str()))
    })
}

// Instructions can answer a request for directions. They never establish
// that the activity was performed or that someone else is responsible.
pub(super) fn direction(q: &str, claim: &str) -> bool {
    let Some(body) = [
        "where should i ",
        "where do i ",
        "where should we ",
        "where do we ",
    ]
    .iter()
    .find_map(|s| q.strip_prefix(s)) else {
        return false;
    };
    let Some((action, item)) = [
        "drop off", "put", "place", "leave", "store", "keep", "return", "hand in", "submit",
        "collect", "pick up", "send", "deliver",
    ]
    .iter()
    .find_map(|&v| {
        body.strip_prefix(v)
            .and_then(|s| s.strip_prefix(' '))
            .map(|item| (v, item))
    }) else {
        return false;
    };
    let verbs: &[&str] = match action {
        "store" | "keep" => &["store", "keep"],
        "put" | "place" => &["place", "put"],
        "leave" | "drop off" => &["leave", "drop off"],
        "hand in" | "submit" => &["hand in", "submit"],
        "collect" | "pick up" => &["collect", "pick up"],
        _ => std::slice::from_ref(&action),
    };
    verbs.iter().any(|v| {
        claim
            .strip_prefix(v)
            .and_then(|s| s.strip_prefix(' '))
            .is_some_and(|rest| complement(Field::Place, action, item, rest))
    })
}

// "When is X at Y reserved for Z?" binds the host and beneficiaries
// independently, with the schedule as the only missing part.
pub(super) fn reserved(body: &str, claim: &str) -> bool {
    let Some(request) = body
        .strip_prefix("is ")
        .or_else(|| body.strip_prefix("are "))
    else {
        return false;
    };
    let Some((item, group)) =
        split(request, "reserved for").or_else(|| split(request, "set aside for"))
    else {
        return false;
    };
    let Some((object, host)) = split(item, "at").or_else(|| split(item, "in")) else {
        return false;
    };
    let Some((venue, rest)) = ["reserves", "reserve", "sets aside", "set aside"]
        .iter()
        .find_map(|v| split(claim, v))
    else {
        return false;
    };
    let Some((what, tail)) = split(rest, "for") else {
        return false;
    };
    same(venue, host) && same(what, object) && complement(Field::When, "reserve", group, tail)
}
