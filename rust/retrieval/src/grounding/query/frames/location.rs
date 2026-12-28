//! A question can name a receptacle or a service point as the grammatical
//! subject when the source instead names its owner. Keep the owner, item
//! and requested type of place separate even when all three words occur.
use super::{guard, noun};
use std::collections::BTreeSet;

pub(in super::super) struct Location {
    actor: String,
    item: String,
    slot: Option<String>,
    relation: Relation,
}

enum Relation {
    Store,
    Nested,
    Accept,
    Feed,
    Rent,
    Borrow,
}

impl Location {
    pub(super) fn parse(text: &str) -> Option<Self> {
        let bind = |actor: &str, item: &str, slot: Option<&str>, relation| {
            (!actor.is_empty() && !item.is_empty() && slot != Some("")).then(|| Self {
                actor: noun(actor),
                item: noun(item),
                slot: slot.map(noun),
                relation,
            })
        };
        if let Some(body) = text.strip_prefix("which ") {
            for action in [" holds ", " hold ", " contains ", " contain "] {
                if let Some((slot, rest)) = body.split_once(action) {
                    let (owner, item) =
                        rest.split_once("’s ").or_else(|| rest.split_once("'s "))?;
                    return bind(owner, item, Some(slot), Relation::Store);
                }
            }
            for action in [" takes ", " take ", " accepts ", " accept "] {
                if let Some((slot, rest)) = body.split_once(action) {
                    let (item, site) = rest.rsplit_once(" at ")?;
                    return bind(site, item, Some(slot), Relation::Accept);
                }
            }
            for action in [" should i use for ", " do i use for ", " can i use for "] {
                if let Some((slot, rest)) = body.split_once(action) {
                    let (item, device) = rest.rsplit_once(" on ")?;
                    return bind(device, item, Some(slot), Relation::Feed);
                }
            }
        }
        let body = text
            .strip_prefix("where at ")
            .or_else(|| text.strip_prefix("where in "))?;
        for instruction in [
            " do you store ",
            " do we store ",
            " do you keep ",
            " do we keep ",
        ] {
            if let Some((container, item)) = body.split_once(instruction) {
                return bind(container, item, None, Relation::Nested);
            }
        }
        let (site, request) = body
            .split_once(" can i ")
            .or_else(|| body.split_once(" can we "))?;
        let (verb, item) = request.split_once(' ')?;
        let action = match verb {
            "hire" | "rent" => Relation::Rent,
            "borrow" => Relation::Borrow,
            _ => return None,
        };
        bind(site, item, None, action)
    }

    pub(super) fn matches(&self, text: &str) -> bool {
        let (verbs, cues): (&[&str], &[&str]) = match self.relation {
            Relation::Nested => return self.nested(text),
            Relation::Store => (
                &[" keeps ", " keep ", " stores ", " store "],
                &[" in ", " on ", " inside "],
            ),
            Relation::Accept => (
                &[" accepts ", " accept ", " takes ", " take "],
                &[" at ", " in "],
            ),
            Relation::Feed => (
                &[
                    " takes ",
                    " take ",
                    " accepts ",
                    " accept ",
                    " feeds ",
                    " feed ",
                ],
                &[" through ", " via "],
            ),
            Relation::Rent => (
                &[
                    " rents ",
                    " rent ",
                    " hires out ",
                    " rent out ",
                    " rents out ",
                ],
                &[" at ", " from "],
            ),
            Relation::Borrow => (
                &[" lends ", " lend ", " loans ", " loan "],
                &[" at ", " from "],
            ),
        };
        verbs.iter().any(|verb| {
            let Some((actor, rest)) = text.split_once(verb) else {
                return false;
            };
            if noun(actor) != self.actor {
                return false;
            }
            cues.iter().any(|cue| {
                let Some((item, site)) = rest.rsplit_once(cue) else {
                    return false;
                };
                // Duration or rate allowed only on rental statements.
                let mut item = item;
                if matches!(self.relation, Relation::Rent) {
                    if let Some((asset, _)) = item.rsplit_once(" by the ").filter(|(_, unit)| {
                        matches!(*unit, "hour" | "day" | "week" | "month" | "year")
                    }) {
                        item = asset;
                    } else if *cue == " from " && !verb.ends_with(" out ") {
                        // "X rents Y from Z" can make X the customer,
                        // rather than identify a rental location at X.
                        return false;
                    }
                }
                if noun(item) != self.item || !site.starts_with("the ") {
                    return false;
                }
                match &self.slot {
                    None => guard::location(&format!("{cue}{site}"), &BTreeSet::new()),
                    Some(slot) => self.identified(site, slot),
                }
            })
        }) || self.direct(text)
    }

    // A nested location must describe a particular part of the
    // requested container. Repeating the container alone isn't enough.
    fn nested(&self, text: &str) -> bool {
        [
            " is kept ",
            " are kept ",
            " is stored ",
            " are stored ",
            " lives ",
            " live ",
        ]
        .iter()
        .any(|verb| {
            let Some((item, location)) = text.split_once(verb) else {
                return false;
            };
            let Some((part, container)) = location
                .rsplit_once(" of ")
                .or_else(|| location.rsplit_once(" inside "))
            else {
                return false;
            };
            noun(item) == self.item
                && noun(container) == self.actor
                && ["on the ", "in the ", "at the "]
                    .iter()
                    .any(|cue| part.starts_with(cue))
                && guard::location(part, &BTreeSet::new())
        })
    }

    // Also support the same argument order as the question. Do not
    // fall through to unordered keyword matching on a role reversal.
    fn direct(&self, text: &str) -> bool {
        let Some(slot) = &self.slot else {
            return false;
        };
        let actions: &[&str] = match self.relation {
            Relation::Accept => &[" accepts ", " accept ", " takes ", " take "],
            Relation::Store => &[" holds ", " hold ", " contains ", " contain "],
            _ => return false,
        };
        actions.iter().any(|verb| {
            let Some((site, rest)) = text.split_once(verb) else {
                return false;
            };
            let pair = match self.relation {
                Relation::Accept => rest.rsplit_once(" at ").map(|(item, actor)| (actor, item)),
                _ => rest.split_once("’s ").or_else(|| rest.split_once("'s ")),
            };
            pair.is_some_and(|(actor, item)| noun(actor) == self.actor && noun(item) == self.item)
                && self.identified(site, slot)
        })
    }

    // A bare repetition ("in the drawer") doesn't say which drawer.
    fn identified(&self, site: &str, slot: &str) -> bool {
        let label = noun(site);
        if label
            .strip_prefix(slot)
            .and_then(|rest| rest.strip_prefix(' '))
            .is_some_and(|id| id.chars().count() == 1 || crate::grounding::is_number(id))
        {
            return true;
        }
        let modifier = label.strip_suffix(slot).and_then(|s| s.strip_suffix(' '));
        modifier.is_some_and(|name| {
            name != self.actor
                && name != self.item
                && !name.is_empty()
                && !name.split_whitespace().any(|w| {
                    matches!(
                        w,
                        "same"
                            | "wrong"
                            | "incorrect"
                            | "specified"
                            | "designated"
                            | "assigned"
                            | "appropriate"
                            | "correct"
                            | "usual"
                            | "other"
                            | "any"
                            | "available"
                            | "required"
                            | "a"
                            | "the"
                            | "of"
                            | "to"
                            | "from"
                            | "in"
                            | "at"
                            | "on"
                    )
                })
        })
    }
}
