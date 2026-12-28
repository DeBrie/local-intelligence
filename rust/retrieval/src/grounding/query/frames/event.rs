//! Compare an event with one missing argument against an asserted event.
//! Nouns cannot move across the verb or substitute for a missing qualifier.
//! Synonyms here apply only in their grammatical role, never to retrieval.
use super::{guard, has_number_or_time, lemma, noun};
use std::collections::BTreeSet;

pub(in super::super) struct Event {
    slot: Slot,
    past: bool,
    actor: String,
    action: &'static str,
    argument: String,
}

enum Slot {
    Actor,
    Site,
    Schedule,
    Item,
}

// The query and evidence can use different inflections or phrasal verbs.
fn predicate(word: &str) -> Option<&'static str> {
    Some(match word {
        "put" | "puts" | "placed" | "place" | "places" | "left" | "leave" | "leaves"
        | "deposit" | "deposits" | "dropoff" | "store" | "stores" | "stored" => "place",
        "meet" | "meets" | "gather" | "gathers" | "gathering" | "meeting" => "meet",
        "collect" | "collects" | "collected" | "pickup" => "collect",
        "record" | "records" | "recorded" | "log" | "logs" | "logged" | "register"
        | "registers" => "record",
        "sendout" | "circulates" | "circulate" | "shares" | "share" | "distributes"
        | "distribute" => "distribute",
        "take" | "takes" | "bring" | "brings" => "bring",
        "held" | "moves" | "move" | "relocates" | "relocate" => "venue",
        "shut" | "shuts" | "close" | "closes" => "close",
        "start" | "starts" | "begin" | "begins" => "start",
        "open" | "opens" => "open",
        _ => return None,
    })
}

fn normalize(text: &str) -> String {
    let mut result = text.replace('’', "'");
    for (phrase, key) in [
        (" pick up ", " pickup "),
        (" picks up ", " pickup "),
        (" drop off ", " dropoff "),
        (" drops off ", " dropoff "),
        (" send out ", " sendout "),
        (" sends out ", " sendout "),
        (" earlier than usual", " early"),
        (" later than usual", " late"),
        (" earlier than normal", " early"),
        (" later than normal", " late"),
    ] {
        if result.contains(phrase) {
            result = result.replace(phrase, key);
        }
    }
    result
}

fn parse(text: &str) -> Option<(String, &'static str, &str)> {
    let mut actor = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let (word, remaining) = rest.split_once(' ').unwrap_or((rest, ""));
        rest = remaining.trim_start();
        if let Some(action) = predicate(word)
            .filter(|_| !actor.is_empty() && !matches!(actor.as_slice(), ["the" | "a" | "an"]))
        {
            if matches!(
                actor.last(),
                Some(&"is" | &"are" | &"will" | &"can" | &"must" | &"should")
            ) {
                actor.pop();
            }
            if actor.is_empty() {
                return None;
            }
            let actor = noun(&actor.join(" "));
            let actor = match actor.as_str() {
                "new hire" | "new employee" | "new starter" | "new recruit" => {
                    "new employee".to_owned()
                }
                _ => actor,
            };
            return Some((actor, action, rest));
        }
        actor.push(word);
    }
    None
}

// Retain the day and the event, e.g. "for Wednesday's orientation"
// and "for orientation on Wednesday".
fn argument(text: &str) -> String {
    let text = text
        .strip_prefix("if ")
        .map(|s| format!("when {s}"))
        .unwrap_or_else(|| text.to_owned());
    let text = text.replace(" is forecast", " is expected");
    if let Some((prep, context)) = text
        .split_once(' ')
        .filter(|(p, _)| matches!(*p, "for" | "to"))
    {
        let context = context.replace(" lesson", " class");
        let event_day = context.rsplit_once(" on ").or_else(|| {
            let (day, event) = context.split_once("'s ")?;
            Some((event, day))
        });
        if let Some((event, day)) = event_day
            .filter(|(_, d)| d.ends_with("day") && has_number_or_time(d, &BTreeSet::new(), true))
        {
            return format!("{prep} {} on {day}", noun(event));
        }
    }
    let mut result = text.as_str();
    for article in ["the ", "a ", "an ", "its ", "their ", "each ", "every "] {
        if let Some(rest) = text.strip_prefix(article) {
            result = rest;
            break;
        }
    }
    let mut terms = result
        .split_whitespace()
        .map(|w| match w {
            "extra" => "spare",
            "booking" => "reservation",
            "telephone" => "phone",
            _ => w,
        })
        .collect::<Vec<_>>();
    if let Some(head) = terms.last_mut() {
        *head = lemma(head);
    }
    terms.join(" ")
}

impl Event {
    pub(super) fn parse(question: &str) -> Option<Self> {
        let text = normalize(question);
        let (interrogative, body) = text.split_once(' ')?;
        if interrogative == "who" {
            let (verb, item) = body.split_once(' ')?;
            let action = predicate(verb)?;
            if matches!(action, "record" | "collect" | "distribute") && !item.is_empty() {
                return Some(Self {
                    slot: Slot::Actor,
                    past: false,
                    actor: String::new(),
                    action,
                    argument: argument(item),
                });
            }
            return None;
        }
        let (aux, body) = body.split_once(' ')?;
        if !matches!(
            aux,
            "did" | "do" | "does" | "can" | "must" | "will" | "should" | "is" | "are"
        ) {
            return None;
        }
        let (actor, action, rest) = parse(body)?;
        let slot = match interrogative {
            "where" if matches!(action, "meet" | "place" | "record" | "collect" | "venue") => {
                Slot::Site
            }
            "when"
                if matches!(
                    action,
                    "open" | "close" | "meet" | "start" | "distribute" | "collect"
                ) =>
            {
                Slot::Schedule
            }
            "what"
                if matches!(aux, "should" | "must")
                    && action == "bring"
                    && rest.starts_with("to ") =>
            {
                Slot::Item
            }
            _ => return None,
        };
        if rest.is_empty()
            && matches!(
                action,
                "place" | "record" | "collect" | "distribute" | "venue"
            )
        {
            return None;
        }
        Some(Self {
            slot,
            past: aux == "did",
            actor,
            action,
            argument: argument(rest),
        })
    }

    // A denied or hypothetical event cannot fill any slot. In
    // particular an instruction is not proof an action took place.
    pub(in super::super) fn incompatible(&self, text: &str) -> bool {
        // Temporal and abstract prepositional phrases are not
        // locations, even if introduced by "at" or "in".
        if matches!(self.slot, Slot::Site)
            && [
                " the end of ",
                " the start of ",
                " the beginning of ",
                " the middle of the day",
                " the hope of ",
                " the care of ",
                " the hands of ",
                " the course of ",
                " the event of ",
                " the absence of ",
                " the name of ",
            ]
            .iter()
            .any(|phrase| text.contains(phrase))
        {
            return true;
        }
        text.split_whitespace().any(|word| {
            matches!(
                word,
                "nobody"
                    | "denies"
                    | "denied"
                    | "deny"
                    | "doubt"
                    | "doubts"
                    | "doubted"
                    | "wrong"
                    | "incorrect"
                    | "allegedly"
                    | "rumoured"
                    | "rumored"
            ) || self.past
                && matches!(
                    word,
                    "can"
                        | "must"
                        | "will"
                        | "may"
                        | "could"
                        | "should"
                        | "would"
                        | "might"
                        | "puts"
                        | "places"
                        | "leaves"
                        | "collects"
                        | "gathers"
                        | "meets"
                        | "logs"
                        | "stores"
                )
        })
    }

    // An unordered keyword match can otherwise change the subject into
    // a recipient or source when the words on both sides are identical.
    pub(in super::super) fn reject_fallback(&self, text: &str) -> bool {
        // No keyword fallback from an unmatched "what should ... bring"
        // request to an optional or differently scoped item.
        if matches!(self.slot, Slot::Item)
            || matches!(self.slot, Slot::Schedule) && self.action == "meet"
        {
            return true;
        }
        // This check is specific to transitive transfers. "The centre
        // opens the pool" and "the pool opens" describe the same event.
        if !matches!(
            self.action,
            "collect" | "distribute" | "bring" | "place" | "record"
        ) || matches!(self.slot, Slot::Actor)
            || self.actor.is_empty()
        {
            return false;
        }
        let text = normalize(&text.to_lowercase());
        let Some((actor, action, tail)) = parse(&text) else {
            return false;
        };
        actor != self.actor
            && action == self.action
            && format!(" {} ", tail.trim_end_matches(['.', '!']))
                .contains(&format!(" {} ", self.actor))
    }

    pub(super) fn matches(&self, text: &str) -> bool {
        let text = normalize(text);
        let Some((actor, action, rest)) = parse(&text) else {
            return false;
        };
        if (!matches!(self.slot, Slot::Actor) && actor != self.actor) || action != self.action {
            return false;
        }
        let empty = BTreeSet::new();
        match self.slot {
            Slot::Actor => {
                !actor.is_empty()
                    && !actor.split_whitespace().any(|word| {
                        matches!(
                            word,
                            "can"
                                | "should"
                                | "will"
                                | "could"
                                | "would"
                                | "may"
                                | "might"
                                | "must"
                                | "to"
                                | "by"
                                | "ask"
                                | "asks"
                                | "help"
                                | "helps"
                        )
                    })
                    && !matches!(
                        actor.as_str(),
                        "someone" | "anyone" | "they" | "it" | "he" | "she" | "we" | "you" | "who"
                    )
                    && !has_number_or_time(&actor, &empty, true)
                    && !text.contains(" can ")
                    && !text.contains(" should ")
                    && !text.contains(" must ")
                    && argument(rest) == self.argument
            }
            Slot::Site => {
                let (object, site) = if matches!(action, "meet" | "venue") {
                    ("", rest)
                } else {
                    let Some((pos, _)) = rest.match_indices(' ').find(|(i, _)| {
                        matches!(
                            rest[i + 1..].split_whitespace().next(),
                            Some(
                                "in" | "into"
                                    | "inside"
                                    | "on"
                                    | "under"
                                    | "behind"
                                    | "at"
                                    | "beside"
                                    | "from"
                                    | "near"
                                    | "outside"
                            )
                        )
                    }) else {
                        return false;
                    };
                    (&rest[..pos], &rest[pos + 1..])
                };
                let (site, scope) = site
                    .match_indices(' ')
                    .find(|(i, _)| {
                        let token = site[i + 1..].split_whitespace().next();
                        matches!(
                            token,
                            Some(
                                "for" | "when" | "during" | "before" | "after" | "until" | "while"
                            )
                        ) || token == Some("on")
                            && site[i + 1..]
                                .split_whitespace()
                                .nth(1)
                                .is_some_and(|day| has_number_or_time(day, &empty, true))
                    })
                    .map_or((site, ""), |(i, _)| (&site[..i], &site[i + 1..]));
                if site.starts_with("from ") && action != "collect" {
                    return false;
                }
                if !site.contains(" the ") && !site.contains(" a ") && !site.contains(" an ") {
                    return false;
                }
                let supplied = format!("{object} {scope}");
                argument(supplied.trim()) == self.argument && guard::location(site, &empty)
            }
            Slot::Schedule => ["on ", "at ", "each ", "every ", "during "]
                .iter()
                .any(|cue| {
                    let Some((event, time)) = rest.rsplit_once(cue) else {
                        return false;
                    };
                    (event.is_empty() || event.ends_with(' '))
                        && argument(event.trim()) == self.argument
                        && {
                            // The first temporal value must belong to
                            // this event, not to a topic or later clause.
                            let mut time = time.strip_prefix("the ").unwrap_or(time);
                            if let Some((ordinal, tail)) = time.split_once(' ') {
                                if matches!(
                                    ordinal,
                                    "first"
                                        | "second"
                                        | "third"
                                        | "fourth"
                                        | "last"
                                        | "next"
                                        | "other"
                                ) {
                                    time = tail;
                                }
                            }
                            let mut parts = time.split_whitespace();
                            let head = parts.next().unwrap_or_default();
                            let next = parts.next();
                            if matches!(head, "morning" | "evening" | "afternoon") {
                                next.is_none() || matches!(next, Some("on" | "of" | "at"))
                            } else {
                                has_number_or_time(head, &empty, true)
                                    || super::super::is_number(head)
                                        && has_number_or_time(time, &empty, true)
                            }
                        }
                }),
            Slot::Item => rest.rsplit_once(" to ").is_some_and(|(item, event)| {
                (text.contains(" should ") || text.contains(" must "))
                    && ["a ", "an ", "the ", "their "]
                        .iter()
                        .any(|prefix| item.starts_with(prefix))
                    && argument(&format!("to {event}")) == self.argument
            }),
        }
    }
}
