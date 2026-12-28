//! Check the kind of detail provided after binding the participants.
use super::{has_clock, has_number_or_time, is_number, Field};
use std::collections::BTreeSet;

#[rustfmt::skip]
const LOCATION_PREPOSITIONS: &[&str] = &[
    "at", "on", "in", "inside", "into", "by", "beside", "under", "above", "near", "behind",
    "opposite", "outside", "from", "to", "below", "beneath",
];

// A place noun must head the first prepositional phrase. "At the
// opening of the museum" and "in the event of a delay" fail this test.
#[rustfmt::skip]
pub(super) const PLACES: &[&str] = &[
    "hall","shop","table","office","building","desk","counter","reception","door",
    "entrance","exit","gate","window","room","cloakroom","classroom","kitchen","garage",
    "gym","studio","station","library","museum","center","centre","terminal","stop",
    "platform","lobby","foyer","yard","park","garden","field","pitch","court",
    "pool","shed","boathouse","clubhouse","bench","stairs","floor","wall","stage",
    "landing","corner","basement","cellar","cupboard","cabinet","shelf","shelves","drawer",
    "rack","shelter","locker","box","basket","tray","bin","container","hook",
    "board","folder","screen","portal","website","page","mailbox","inbox","fridge",
    "freezer","pantry","bag","van","truck","depot","warehouse","store","market",
    "tent","pier","dock","bridge","square","fountain","café","bakery","restaurant",
    "workshop","theatre","theater","hotel","street","road","trailer","canteen","jar",
    "cart","trolley","lift","tower","pharmacy","cape","arch","cove","chest",
    "fence","barn","orchard","sundial","beacon","slope","ridge","creek","river",
    "stream","canal","harbour","harbor","raft","pond","trail","woods","forest",
    "valley","attic","porch","windmill","lodge","vestibule","corridor","veranda","verandah",
    "refrigerator","courtyard","pavement","sidewalk","marina","balcony","mezzanine","chapel","church",
    "mosque","temple","cathedral","arena","stadium","campus","complex","pavilion","school",
    "academy","college","university","factory","mill","observatory","island","marketplace","gallery",
    "auditorium","ballroom","plaza","cafeteria","grounds","beach","lake","reserve","headquarters",
    "step","house","cage","bar","hut","rail","noticeboard","pocket","vault",
    "case","envelope","sack","crate","kiosk",
];

#[rustfmt::skip]
const RECURRING_DAYS: &[&str] = &[
    "mondays", "tuesdays", "wednesdays", "thursdays", "fridays", "saturdays", "sundays",
    "weekdays", "weekends",
];

#[rustfmt::skip]
const NESTED_PLACES: &[&str] = &[
    "in","at","by","under","behind","beneath","above","of","beside","inside","near","outside","on",
];

#[rustfmt::skip]
const LOCATION_EXCLUSIONS: &[&str] = &[
    "wrong","former","future","temporary","except","before","after","until","during","when",
    "without","instead","once","only","every","each","for","as","that","which","where","with",
    "opening","closing","to","from",
];

pub(in crate::grounding::query) fn physical(site: &str) -> bool {
    if let Some(place) = site.strip_prefix("at the end of the ") {
        return PLACES.contains(&place);
    }
    let Some((prep, tail)) = site.split_once(' ') else {
        return false;
    };
    if !LOCATION_PREPOSITIONS.contains(&prep)
        || has_number_or_time(tail, &BTreeSet::new(), true)
        || has_clock(site)
        || tail
            .split_whitespace()
            .any(|w| LOCATION_EXCLUSIONS.contains(&w))
    {
        return false;
    }
    let mut head = "";
    for word in tail.split_whitespace() {
        if NESTED_PLACES.contains(&word) {
            if head == "case" {
                return false;
            }
            break;
        }
        if !head.is_empty() && is_number(word) && tail.ends_with(word) {
            break;
        }
        head = word;
    }
    PLACES.contains(&head) || PLACES.contains(&head.trim_end_matches('s'))
}

#[rustfmt::skip]
const WEEK_PARTS: &[&str] = &[
    "monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday", "weekday",
    "weekend",
];

#[rustfmt::skip]
const CALENDAR_WORDS: &[&str] = &[
    "am", "pm", "o'clock", "past", "to", "noon", "midnight", "morning", "evening", "afternoon","mornings","evenings","afternoons","nights",
    "night", "first", "second", "third", "fourth", "final", "last", "working", "business", "other", "alternate",
    "the", "of", "each", "every", "week", "weeks", "day", "days", "month", "months", "year", "quarter","quarters","fortnight","fortnights",
    "years", "hour", "hours", "minutes", "january", "february", "march", "april", "may", "june",
    "july", "august", "september", "october", "november", "december",
];

pub(super) fn weekday(text: &str) -> bool {
    text.split_whitespace()
        .any(|w| WEEK_PARTS.contains(&w.trim_end_matches(['.', ',', '!', 's'])))
}

fn time(tail: &str, kind: Field) -> bool {
    if matches!(
        tail,
        "daily" | "weekly" | "monthly" | "annually" | "yearly" | "hourly" | "fortnightly"
    ) {
        return matches!(kind, Field::Frequency | Field::When);
    }
    let Some((prep, rest)) = tail.split_once(' ') else {
        return false;
    };
    if matches!(prep, "before" | "after" | "at")
        && matches!(
            rest,
            "breakfast"
                | "lunch"
                | "dinner"
                | "supper"
                | "daybreak"
                | "nightfall"
                | "recess"
                | "dusk"
                | "dawn"
                | "sunset"
                | "sunrise"
                | "midday"
        )
    {
        return kind == Field::When;
    }
    if !matches!(
        prep,
        "on" | "in" | "at" | "every" | "each" | "by" | "before" | "after"
    ) {
        return false;
    }
    let periodic = matches!(prep, "every" | "each")
        || rest.starts_with("alternate ")
        || rest.contains(" each ")
        || rest.contains(" every ")
        || prep == "on" && RECURRING_DAYS.contains(&rest);
    if kind == Field::Frequency && !periodic {
        return false;
    }
    // A clock reading or date needs to be the answer itself. In
    // "at two desks" the numeral instead qualifies the following noun.
    if !rest.split_whitespace().all(|w| {
        is_number(w)
            || has_clock(w)
            || CALENDAR_WORDS.contains(&w)
            || WEEK_PARTS.contains(&w.trim_end_matches('s'))
    }) {
        return false;
    }
    if matches!(
        rest.split_whitespace().last(),
        Some(
            "hour"
                | "hours"
                | "minutes"
                | "weeks"
                | "days"
                | "months"
                | "years"
                | "day"
                | "month"
                | "year"
                | "quarter"
                | "quarters"
                | "fortnight"
                | "fortnights"
                | "week"
        )
    ) {
        return periodic && kind != Field::Clock;
    }
    has_clock(tail)
        || kind != Field::Clock
            && (has_number_or_time(tail, &BTreeSet::new(), true)
                || rest
                    .split_whitespace()
                    .next()
                    .is_some_and(|w| WEEK_PARTS.contains(&w.trim_end_matches('s'))))
}

pub(in crate::grounding::query) fn detail(kind: Field, action: &str, rest: &str) -> bool {
    match kind {
        Field::Year => rest
            .strip_prefix("in ")
            .is_some_and(|year| year.len() == 4 && year.parse::<u16>().is_ok()),
        Field::Day => {
            time(rest, Field::When)
                && rest
                    .split_whitespace()
                    .any(|w| WEEK_PARTS.contains(&w.trim_end_matches('s')))
        }
        Field::Place => {
            physical(rest)
                && (!rest.starts_with("from ")
                    || matches!(action, "depart" | "collect" | "start" | "rentfrom"))
                && (!rest.starts_with("to ")
                    || matches!(
                        action,
                        "deliver" | "dispatch" | "send" | "move" | "ship" | "carry"
                    ))
        }
        Field::Method => ["by ", "via ", "using ", "with "].iter().any(|p| {
            rest.strip_prefix(p).is_some_and(|tool| {
                !tool.is_empty()
                    && !has_number_or_time(tool, &BTreeSet::new(), true)
                    && !has_clock(tool)
                    && !physical(rest)
                    && !tool.contains(" for ")
                    && !tool.split_whitespace().any(|w| {
                        matches!(
                            w,
                            "without"
                                | "unless"
                                | "except"
                                | "before"
                                | "after"
                                | "until"
                                | "at"
                                | "when"
                                | "mistake"
                                | "accident"
                                | "chance"
                                | "default"
                                | "request"
                                | "mistakenly"
                                | "difficulty"
                        )
                    })
                    && (*p != "by "
                        || tool.split_whitespace().next().is_some_and(|w| {
                            w.ends_with("ing")
                                || matches!(
                                    w,
                                    "mail"
                                        | "post"
                                        | "phone"
                                        | "email"
                                        | "courier"
                                        | "text"
                                        | "bus"
                                        | "train"
                                        | "car"
                                        | "hand"
                                )
                        }))
                    && !matches!(tool, "someone" | "something" | "a method" | "a tool")
            })
        }),
        Field::Reason
            if rest.starts_with("so ")
                && matches!(
                    rest.split_whitespace().nth(1),
                    Some("he" | "she" | "they" | "we" | "you" | "it")
                ) =>
        {
            rest.split_whitespace().count() >= 5
        }
        Field::Reason if rest.starts_with("to ") => {
            let mut words = rest.split_whitespace().skip(1);
            matches!(
                words.next(),
                Some(
                    "avoid"
                        | "prevent"
                        | "reduce"
                        | "keep"
                        | "protect"
                        | "stop"
                        | "save"
                        | "allow"
                        | "help"
                        | "ensure"
                        | "minimize"
                        | "minimise"
                        | "make"
                        | "provide"
                        | "encourage"
                        | "improve"
                        | "limit"
                        | "preserve"
                        | "increase"
                        | "decrease"
                        | "maintain"
                        | "inspect"
                        | "check"
                        | "remove"
                        | "support"
                        | "attract"
                        | "deter"
                        | "discourage"
                )
            ) && words.next().is_some_and(|w| {
                !matches!(w, "it" | "a" | "the" | "this" | "that") || words.next().is_some()
            })
        }
        Field::Reason => ["because ", "so that ", "in order to "].iter().any(|p| {
            rest.strip_prefix(p)
                .is_some_and(|s| s.split_whitespace().count() >= 2)
        }),
        Field::Clock | Field::When | Field::Frequency => time(rest, kind),
    }
}
