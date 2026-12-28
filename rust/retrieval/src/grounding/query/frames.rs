//! A few constructions reverse grammatical roles, e.g. borrowing an item
//! from an institution vs the institution lending the item. Compare their
//! arguments separately. A match requires an explicit answer in this
//! clause, including its type and any named parties or time restrictions.
use super::super::{guard, has_clock, has_number_or_time, lexicon::lemma};
use std::collections::BTreeSet;
mod event;
mod location;
mod service;
use service::Service;

pub(super) enum Frame {
    Recipient(Transfer),
    Service(Service),
    Event(event::Event),
    Location(location::Location),
    Approval(String, String),
    Refund(String),
    TeamSize(String, String),
    Storage(String),
    Entrance(String),
    Order(String, String),
    Borrow(String, String, Option<String>),
    Hours(String, String),
    Unclaimed(String),
    Ingredient(String, String),
    Simultaneous(String, String),
}

// Preserve modifier order, prepositions, identifiers and single letters.
// Only normalize articles at the start and the number of the head noun.
fn noun(text: &str) -> String {
    let text = ["the ", "a ", "an ", "my "]
        .into_iter()
        .find_map(|prefix| text.strip_prefix(prefix))
        .unwrap_or(text);
    let (modifiers, head) = text.rsplit_once(' ').unwrap_or(("", text));
    format!("{} {}", modifiers, lemma(head)).trim().to_owned()
}

fn order(item: &str) -> String {
    let item = noun(item);
    match item.strip_prefix("special ") {
        Some(product) => format!("custom {product}"),
        None => item,
    }
}

// A lender or donor is the grammatical subject in a statement but the
// source in a recipient question. Bind both arguments before looking at the
// recipient, so that reversing the parties cannot supply the same answer.
pub(super) struct Transfer {
    source: String,
    object: String,
    loan: bool,
    organization: bool,
}

impl Transfer {
    fn parse(question: &str) -> Option<Self> {
        let (body, organization) = if let Some(body) = question.strip_prefix("who ") {
            (body, false)
        } else {
            (
                question
                    .strip_prefix("which organisations ")
                    .or_else(|| question.strip_prefix("which organizations "))?,
                true,
            )
        };
        let (rest, loan) = if let Some(rest) = body
            .strip_prefix("can borrow ")
            .or_else(|| body.strip_prefix("may borrow "))
        {
            (rest, true)
        } else {
            (
                body.strip_prefix("gets ")
                    .or_else(|| body.strip_prefix("receives "))
                    .or_else(|| body.strip_prefix("receive "))?,
                false,
            )
        };
        let (object, source) = rest.split_once(" from ")?;
        if object.is_empty() || source.is_empty() {
            return None;
        }
        Some(Self {
            object: noun(object),
            source: noun(source),
            loan,
            organization,
        })
    }

    fn matches(&self, text: &str) -> bool {
        let actions: &[(&str, &str)] = if self.loan {
            &[(" lends ", " to "), (" lend ", " to ")]
        } else {
            &[
                (" gives ", " to "),
                (" give ", " to "),
                (" donates ", " to "),
                (" donate ", " to "),
                (" distributes ", " to "),
                (" shares ", " with "),
                (" share ", " with "),
            ]
        };
        actions.iter().any(|(action, prep)| {
            let Some((source, rest)) = text.split_once(action) else {
                return false;
            };
            let Some((object, target)) = rest.split_once(prep) else {
                return false;
            };
            let target = target.strip_prefix("the ").unwrap_or(target);
            if noun(source) != self.source
                || target.is_empty()
                || target.split_whitespace().any(|w| {
                    matches!(
                        w,
                        "anyone"
                            | "someone"
                            | "somebody"
                            | "others"
                            | "them"
                            | "it"
                            | "him"
                            | "her"
                            | "if"
                            | "unless"
                            | "or"
                            | "instead"
                            | "nobody"
                    )
                })
            {
                return false;
            }
            let object = noun(object);
            if self.object != object
                && (self.loan
                    || !self.object.starts_with("spare ")
                    || self.object.strip_prefix("spare ") != object.strip_prefix("surplus "))
            {
                return false;
            }
            // "to" also introduces purposes ("to raise funds"). Require
            // an explicit kind of recipient, ignoring location and fee.
            let group = target
                .split(" for ")
                .next()
                .unwrap_or_default()
                .split(" at ")
                .next()
                .unwrap_or_default();
            let Some(head) = group.split_whitespace().last() else {
                return false;
            };
            let role = lemma(head);
            let organization = matches!(
                role,
                "school"
                    | "college"
                    | "club"
                    | "society"
                    | "charity"
                    | "organization"
                    | "organisation"
                    | "association"
                    | "library"
                    | "company"
                    | "museum"
            );
            organization
                || !self.organization
                    && matches!(
                        role,
                        "member"
                            | "teacher"
                            | "team"
                            | "participant"
                            | "resident"
                            | "family"
                            | "visitor"
                            | "volunteer"
                            | "staff"
                            | "employee"
                            | "customer"
                            | "student"
                    )
        })
    }
}

impl Frame {
    pub(super) fn parse(question: &str) -> Option<Self> {
        if let Some(work) = question
            .strip_prefix("who must sign off on ")
            .or_else(|| question.strip_prefix("who must approve "))
        {
            if let Some((item, task)) = work.split_once(" before ") {
                if task.ends_with("ing") && !task.contains(' ') && !item.is_empty() {
                    return Some(Self::Approval(noun(item), task.to_owned()));
                }
            }
        }
        if let Some(asset) = question.strip_prefix("when is ").and_then(|body| {
            body.strip_suffix(" deposit refunded")
                .or_else(|| body.strip_suffix(" deposit returned"))
        }) {
            if !matches!(asset, "" | "a" | "the" | "my") {
                return Some(Self::Refund(noun(asset)));
            }
        }
        if let Some(location) = location::Location::parse(question) {
            return Some(Self::Location(location));
        }
        if let Some(service) = Service::parse(question) {
            return Some(Self::Service(service));
        }
        if let Some(transfer) = Transfer::parse(question) {
            return Some(Self::Recipient(transfer));
        }
        if let Some(body) = question
            .strip_prefix("how many people work together to ")
            .or_else(|| question.strip_prefix("how many people are needed to "))
        {
            let (verb, object) = body.split_once(' ')?;
            return Some(Self::TeamSize(verb.to_owned(), noun(object)));
        }
        if let Some(item) = question
            .strip_prefix("how should i put ")
            .and_then(|body| body.strip_suffix(" away"))
            .or_else(|| question.strip_prefix("how should i store "))
        {
            return Some(Self::Storage(noun(item)));
        }
        if let Some(site) = ["which door", "which entrance"].iter().find_map(|p| {
            question
                .strip_prefix(p)?
                .strip_prefix(" should a courier use at ")
                .or_else(|| {
                    question
                        .strip_prefix(p)?
                        .strip_prefix(" should delivery drivers use at ")
                })
        }) {
            return Some(Self::Entrance(noun(site)));
        }
        if let Some(body) = ["how do i place ", "how can i place ", "how should i place "]
            .into_iter()
            .find_map(|prefix| question.strip_prefix(prefix))
        {
            let (item, supplier) = body.split_once(" with ")?;
            if item.ends_with(" order") || item.ends_with(" orders") {
                return Some(Self::Order(order(item), noun(supplier)));
            }
        }
        if let Some(body) = question.strip_prefix("how long is the loan period for ") {
            let (item, lender) = body.split_once(" from ")?;
            return Some(Self::Borrow(noun(item), noun(lender), None));
        }
        if let Some((borrower, body)) = question
            .strip_prefix("how long can ")
            .and_then(|q| q.split_once(" borrow "))
        {
            let (item, lender) = body.split_once(" from ")?;
            return Some(Self::Borrow(noun(item), noun(lender), Some(noun(borrower))));
        }
        if let Some(body) = question
            .strip_prefix("how late can i use ")
            .or_else(|| question.strip_prefix("how late can we use "))
        {
            let (facility, day) = body.split_once(" on ")?;
            return Some(Self::Hours(noun(facility), noun(day)));
        }
        if let Some(body) = question
            .strip_prefix("what becomes of ")
            .or_else(|| question.strip_prefix("what happens to "))
        {
            let item = body
                .strip_suffix(" that nobody picks up")
                .or_else(|| body.strip_suffix(" that nobody collects"))
                .or_else(|| body.strip_suffix(" that no one collects"))
                .or_else(|| body.strip_prefix("unclaimed "))?;
            return Some(Self::Unclaimed(noun(item)));
        }
        if let Some(body) = question
            .strip_prefix("what kind of ")
            .or_else(|| question.strip_prefix("what type of "))
        {
            let (ingredient, product) = body
                .split_once(" go into ")
                .or_else(|| body.split_once(" goes into "))?;
            return Some(Self::Ingredient(noun(ingredient), noun(product)));
        }
        if let Some(body) = question.strip_prefix("how many ") {
            let body = body
                .strip_suffix(" at once")
                .or_else(|| body.strip_suffix(" at a time"))?;
            let (item, rest) = body.split_once(" can ")?;
            let borrower = rest
                .strip_suffix(" have out on loan")
                .or_else(|| rest.strip_suffix(" borrow"))?;
            return Some(Self::Simultaneous(noun(item), noun(borrower)));
        }
        event::Event::parse(question).map(Self::Event)
    }

    pub(super) fn matches(&self, text: &str) -> bool {
        let lower = text.to_lowercase();
        let text = lower.trim_end_matches(['.', '!', ';']);
        if text.contains([',', ';'])
            || text.contains(": ")
            || [
                " and ",
                " but ",
                " while ",
                " except ",
                " unless ",
                " instead ",
                " only if ",
                " may not ",
                " might ",
            ]
            .iter()
            .any(|p| text.contains(p))
        {
            return false;
        }
        match self {
            Self::Recipient(transfer) => transfer.matches(text),
            Self::Service(service) => service.matches(text),
            Self::Event(event) => event.matches(text),
            Self::Location(location) => location.matches(text),
            // The requester of approval is not the approver. Require the
            // same operation and object besides the named authority.
            Self::Approval(item, task) => [" must obtain ", " must get ", " must receive "]
                .iter()
                .any(|verb| {
                    let Some((_, request)) = text.split_once(verb) else {
                        return false;
                    };
                    let Some((authority, action)) = request
                        .strip_prefix("written ")
                        .unwrap_or(request)
                        .strip_prefix("approval from ")
                        .and_then(|rest| rest.split_once(" before "))
                    else {
                        return false;
                    };
                    guard::recipient_role(authority)
                        && action
                            .split_once(' ')
                            .is_some_and(|(word, object)| word == task && noun(object) == *item)
                }),
            // A deposit refund can be triggered by returning an item.
            // Require a direct condition on the same asset, not just a
            // nearby return deadline or a generic mention of deposits.
            Self::Refund(asset) => [
                " get the deposit back when ",
                " gets the deposit back when ",
            ]
            .iter()
            .any(|verb| {
                let Some((_, event)) = text.split_once(verb) else {
                    return false;
                };
                ["they return ", "you return ", "we return "]
                    .iter()
                    .any(|subject| {
                        event
                            .strip_prefix(subject)
                            .is_some_and(|item| noun(item) == *asset)
                    })
            }),
            Self::TeamSize(verb, object) => {
                let Some((action, number)) = text.rsplit_once(" in ") else {
                    return false;
                };
                if !matches!(number, "pairs" | "threes" | "fours")
                    && !number
                        .strip_prefix("groups of ")
                        .is_some_and(super::is_number)
                {
                    return false;
                }
                let mut words = action.split_whitespace();
                let Some((actor, task)) = words.find_map(|w| {
                    let action_word = lemma(w);
                    if action_word != verb && !(verb == "assess" && action_word == "review") {
                        return None;
                    }
                    action.split_once(&format!(" {w} "))
                }) else {
                    return false;
                };
                actor.split_whitespace().next_back().is_some_and(|who| {
                    matches!(
                        lemma(who),
                        "team"
                            | "staff"
                            | "worker"
                            | "employee"
                            | "volunteer"
                            | "reviewer"
                            | "inspector"
                    )
                }) && noun(task) == *object
            }
            Self::Storage(item) => {
                // An imperative with an explicit orientation
                // supplies a method. The storage location alone does not.
                let Some((verb, rest)) = text.split_once(' ') else {
                    return false;
                };
                matches!(
                    verb,
                    "hang" | "stack" | "lay" | "store" | "keep" | "place" | "pack"
                ) && [
                    " upside down",
                    " upright",
                    " flat",
                    " vertically",
                    " horizontally",
                ]
                .iter()
                .any(|cue| {
                    rest.split_once(cue).is_some_and(|(object, tail)| {
                        noun(object) == *item && (tail.is_empty() || tail.starts_with(' '))
                    })
                })
            }
            Self::Entrance(site) => {
                let Some((door, destination)) = text
                    .strip_prefix("use the ")
                    .and_then(|s| s.split_once(" for deliveries to "))
                else {
                    return false;
                };
                door.split_once(' ').is_some_and(|(label, kind)| {
                    !label.is_empty() && matches!(kind, "entrance" | "door" | "gate")
                }) && noun(destination) == *site
            }
            Self::Order(product, supplier) => {
                let Some((actor, tail)) = text
                    .split_once(" takes ")
                    .or_else(|| text.split_once(" accepts "))
                else {
                    return false;
                };
                let Some(item) = tail
                    .rsplit_once(" by ")
                    .filter(|(_, m)| guard::channel(m))
                    .map(|(item, _)| item)
                    .or_else(|| {
                        [" in person", " online", " via the website"]
                            .iter()
                            .find_map(|suffix| tail.strip_suffix(suffix))
                    })
                else {
                    return false;
                };
                noun(actor) == *supplier && order(item) == *product
            }
            Self::Borrow(product, supplier, borrower) => {
                let Some((actor, tail)) = text
                    .split_once(" lends ")
                    .or_else(|| text.split_once(" lend "))
                else {
                    return false;
                };
                let tail = tail.strip_prefix("out ").unwrap_or(tail);
                let Some((item, duration)) = tail.split_once(" for ") else {
                    return false;
                };
                let item = if let Some(group) = borrower {
                    let Some((product, target)) = item.split_once(" to ") else {
                        return false;
                    };
                    if noun(target) != *group {
                        return false;
                    }
                    product
                } else {
                    item
                };
                let duration = duration.strip_prefix("up to ").unwrap_or(duration);
                let duration = duration.strip_suffix(" at a time").unwrap_or(duration);
                let duration = duration
                    .strip_prefix("a ")
                    .map(|unit| format!("one {unit}"))
                    .unwrap_or_else(|| duration.to_owned());
                noun(actor) == *supplier
                    && noun(item) == *product
                    && duration.split_whitespace().count() == 2
                    && (has_number_or_time(&duration, &BTreeSet::new(), false)
                        || duration.split_once(' ').is_some_and(|(n, unit)| {
                            super::is_number(n)
                                && matches!(unit, "term" | "terms" | "semester" | "semesters")
                        }))
            }
            Self::Hours(facility, day) => {
                let Some((subject, tail)) = text
                    .split_once(" closes at ")
                    .or_else(|| text.split_once(" shuts at "))
                else {
                    return false;
                };
                let Some((time, scope)) = tail.split_once(" on ") else {
                    return false;
                };
                let scope = noun(scope);
                let matches = scope == *day
                    || match scope.as_str() {
                        "weekday" => matches!(
                            day.as_str(),
                            "monday" | "tuesday" | "wednesday" | "thursday" | "friday"
                        ),
                        "weekend" => matches!(day.as_str(), "saturday" | "sunday"),
                        _ => false,
                    };
                let time = time
                    .strip_suffix(" pm")
                    .or_else(|| time.strip_suffix(" am"))
                    .unwrap_or(time);
                matches
                    && noun(subject) == *facility
                    && !time.contains(' ')
                    && has_clock(&format!("at {time}"))
            }
            Self::Unclaimed(item) => {
                let Some(tail) = text.strip_prefix("unclaimed ") else {
                    return false;
                };
                [
                    " go to ",
                    " goes to ",
                    " are sent to ",
                    " is sent to ",
                    " are donated to ",
                    " is donated to ",
                ]
                .iter()
                .any(|verb| {
                    tail.split_once(verb)
                        .is_some_and(|(what, where_to)| noun(what) == *item && !where_to.is_empty())
                })
            }
            Self::Ingredient(ingredient, product) => {
                let Some((subject, item)) = text
                    .split_once(" contains ")
                    .or_else(|| text.split_once(" contain "))
                else {
                    return false;
                };
                let Some((modifier, head)) = item.rsplit_once(' ') else {
                    return false;
                };
                noun(subject) == *product
                    && lemma(head) == ingredient
                    && modifier.split_whitespace().count() == 1
                    && !matches!(
                        modifier,
                        "some" | "many" | "the" | "a" | "an" | "few" | "any" | "more" | "less"
                    )
                    && modifier.chars().all(char::is_alphabetic)
                    && !super::is_number(modifier)
            }
            Self::Simultaneous(item, borrower) => {
                let Some(body) = text
                    .strip_suffix(" at a time")
                    .or_else(|| text.strip_suffix(" at once"))
                else {
                    return false;
                };
                let Some((who, objects)) = body
                    .split_once(" can borrow ")
                    .or_else(|| body.split_once(" may borrow "))
                else {
                    return false;
                };
                let who = noun(who.strip_prefix("each ").unwrap_or(who));
                let Some((count, object)) = objects
                    .strip_prefix("up to ")
                    .unwrap_or(objects)
                    .split_once(' ')
                else {
                    return false;
                };
                (who == *borrower || borrower == "group" && who == "team")
                    && noun(object) == *item
                    && super::is_number(count)
            }
        }
    }
}
