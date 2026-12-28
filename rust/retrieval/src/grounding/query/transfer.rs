//! Treat a transfer as a sender, a recipient and an item. Converting
//! between voices or changing perspective must retain every named party,
//! time and condition. In particular a loan is not an outright gift.
use super::{actor, slots};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Issue,
    Loan,
    Send,
    Award,
    Get,
}

struct Transfer<'a> {
    from: Option<&'a str>,
    to: &'a str,
    item: &'a str,
    kind: Kind,
    past: bool,
}

fn without_article(text: &str) -> &str {
    ["the ", "a ", "an "]
        .iter()
        .find_map(|p| text.strip_prefix(p))
        .unwrap_or(text)
}

// Boundaries matter for "the staff issued cards to students" versus
// "the staff issued student cards". Never guess the indirect object.
fn fact(s: &str) -> Option<Transfer<'_>> {
    for (present, third, past, kind) in [
        ("give", "gives", "gave", Kind::Issue),
        ("issue", "issues", "issued", Kind::Issue),
        ("lend", "lends", "lent", Kind::Loan),
        ("send", "sends", "sent", Kind::Send),
        ("award", "awards", "awarded", Kind::Award),
        ("supply", "supplies", "supplied", Kind::Issue),
        ("hand", "hands", "handed", Kind::Issue),
    ] {
        for verb in [present, third, past] {
            if let Some((from, tail)) = slots::split(s, verb) {
                let (item, to) = if let Some(pair) = slots::split(tail, "to") {
                    pair
                } else if present == "supply" {
                    let (to, item) = slots::split(tail, "with")?;
                    (item, to)
                } else {
                    // An article separating the recipient and concrete
                    // item disambiguates "gives each student a badge".
                    let (to, item) = tail.match_indices(' ').find_map(|(i, _)| {
                        let item = &tail[i + 1..];
                        (without_article(item) != item && concrete(item))
                            .then_some((&tail[..i], item))
                    })?;
                    (item, to)
                };
                return Some(Transfer {
                    from: Some(from),
                    to,
                    item,
                    kind,
                    past: verb == past,
                });
            }
        }
    }
    for (v, k, past) in [
        ("receive", Kind::Get, false),
        ("receives", Kind::Get, false),
        ("received", Kind::Get, true),
        ("get", Kind::Get, false),
        ("gets", Kind::Get, false),
        ("got", Kind::Get, true),
        ("borrow", Kind::Loan, false),
        ("borrows", Kind::Loan, false),
        ("borrowed", Kind::Loan, true),
        ("is given", Kind::Issue, false),
        ("are given", Kind::Issue, false),
        ("is issued", Kind::Issue, false),
        ("are issued", Kind::Issue, false),
        ("was issued", Kind::Issue, true),
        ("were issued", Kind::Issue, true),
        ("was given", Kind::Issue, true),
        ("were given", Kind::Issue, true),
        ("was awarded", Kind::Award, true),
        ("were awarded", Kind::Award, true),
    ] {
        if let Some((to, tail)) = slots::split(s, v) {
            let prep = if v.contains(' ') { "by" } else { "from" };
            let (item, from) = slots::split(tail, prep).map_or((tail, None), |(i, f)| (i, Some(f)));
            return Some(Transfer {
                from,
                to,
                item,
                kind: k,
                past,
            });
        }
    }
    None
}

fn participant(a: &str, b: &str) -> bool {
    let a = without_article(a);
    let b = without_article(b);
    if a == b {
        return !a.is_empty();
    }
    // Keep the whole owner and role on opposite sides of "of".
    let invert = |s: &str| {
        s.split_once(" of ").and_then(|(role, owner)| {
            matches!(
                role,
                "winner"
                    | "winners"
                    | "members"
                    | "staff"
                    | "director"
                    | "employees"
                    | "students"
                    | "visitors"
                    | "residents"
                    | "participants"
                    | "organizers"
                    | "organisers"
            )
            .then(|| format!("{} {role}", without_article(owner)))
        })
    };
    invert(a).is_some_and(|s| s == b) || invert(b).is_some_and(|s| s == a)
}

// An unqualified request for "what" needs actual contents. Don't
// fill it with an indirect object, amount, generic noun or adverb.
fn concrete(text: &str) -> bool {
    let mut words = without_article(text).split_whitespace();
    let Some(head) = words.next_back() else {
        return false;
    };
    const ITEMS: &str =
        "card cards ticket tickets certificate certificates badge badges key keys pass passes
        voucher vouchers permit permits photograph photographs photo photos medal medals prize
        prizes trophy trophies award awards book books bowl bowls bag bags kit kits shirt shirts
        uniform uniforms apron aprons jacket jackets helmet helmets tool tools pen pens map maps
        form forms copy copies receipt receipts letter letters notice notices package packages
        parcel parcels packet packets bottle bottles guitar guitars glass glasses camera cameras
        tablet tablets laptop laptops flashlight flashlights torch torches binoculars umbrella
        umbrellas bicycle bicycles bike bikes scooter scooters canoe canoes kayak kayaks car
        cars trailer trailers microscope microscopes racket rackets racquet racquets instrument
        instruments shoe shoes boot boots costume costumes invitation invitations subscription
        membership discount refund payment payments bonus grant grants";
    ITEMS.split_whitespace().any(|w| w == head)
        && words.clone().count() <= 5
        && !words.any(|w| {
            matches!(
                w,
                "during"
                    | "before"
                    | "by"
                    | "after"
                    | "to"
                    | "instead"
                    | "for"
                    | "in"
                    | "at"
                    | "on"
                    | "without"
                    | "from"
                    | "with"
                    | "their"
                    | "his"
                    | "her"
                    | "each"
                    | "every"
            )
        })
}

pub(super) fn matches(q: &str, original: &str, lower: &str) -> bool {
    let q = q.trim_end_matches('?');
    if !q.starts_with("what ") && !q.starts_with("who ") {
        return false;
    }
    let s = lower.trim_end_matches(['.', '!']);
    if s.contains([',', ';', ':', '?'])
        || s.split_whitespace().any(|w| {
            matches!(
                w,
                "and"
                    | "but"
                    | "or"
                    | "if"
                    | "only"
                    | "unless"
                    | "without"
                    | "instead"
                    | "except"
                    | "normally"
                    | "sometimes"
                    | "usually"
                    | "may"
                    | "should"
                    | "can"
                    | "must"
                    | "will"
                    | "could"
                    | "would"
                    | "might"
                    | "never"
                    | "previously"
                    | "plans"
                    | "claims"
                    | "allegedly"
                    | "someone"
                    | "nobody"
                    | "that"
                    | "who"
            )
        })
    {
        return false;
    }
    let Some(t) = fact(s) else { return false };
    if let Some(body) = q.strip_prefix("who ") {
        for (verb, past) in [
            ("gets ", false),
            ("receives ", false),
            ("got ", true),
            ("received ", true),
        ] {
            if let Some(rest) = body.strip_prefix(verb) {
                let (item, from) =
                    slots::split(rest, "from").map_or((rest, None), |(a, b)| (a, Some(b)));
                return t.past == past
                    && !matches!(t.kind, Kind::Loan | Kind::Send)
                    && actor::actor(t.to, original)
                    && slots::same(item, t.item)
                    && match (from, t.from) {
                        (Some(x), Some(y)) => participant(x, y),
                        (None, Some(y)) => slots::plain_source(y) || actor::actor(y, original),
                        (None, None) => true,
                        _ => false,
                    };
            }
        }
        if t.kind == Kind::Loan {
            if let Some(from) = t.from {
                let verb = if t.past { "lent " } else { "lends " };
                if let Some(request) = body.strip_prefix(verb) {
                    return actor::actor(from, original)
                        && (slots::split(request, "to").is_some_and(|(item, to)| {
                            participant(to, t.to) && slots::same(item, t.item)
                        }) || request.match_indices(' ').any(|(i, _)| {
                            participant(&request[..i], t.to)
                                && slots::same(&request[i + 1..], t.item)
                        }));
                }
            }
        }
        return false;
    }
    let Some((aux, request)) = q.strip_prefix("what ").and_then(|s| s.split_once(' ')) else {
        return false;
    };
    if matches!(aux, "can" | "may") && t.kind == Kind::Loan && !t.past && concrete(t.item) {
        return slots::split(request, "borrow from").is_some_and(|(who, supplier)| {
            participant(who, t.to) && t.from.is_some_and(|from| participant(from, supplier))
        });
    }
    if !matches!(aux, "did" | "does" | "do") || t.past != (aux == "did") || !concrete(t.item) {
        return false;
    }
    for verb in ["get", "receive", "borrow"] {
        let (task, provider) =
            slots::split(request, "from").map_or((request, None), |(a, b)| (a, Some(b)));
        let Some(who) = task.strip_suffix(&format!(" {verb}")) else {
            continue;
        };
        if !participant(who, t.to)
            || (verb == "borrow") != (t.kind == Kind::Loan)
            || t.kind == Kind::Send
        {
            return false;
        }
        return match (provider, t.from) {
            (Some(a), Some(b)) => participant(a, b),
            (None, None) => true,
            (None, Some(agent)) => slots::plain_source(agent) || actor::actor(agent, original),
            _ => false,
        };
    }
    false
}
