use super::{guard, noun};
use crate::grounding::{has_number_or_time, values::is_money};
use std::collections::BTreeSet;

// Preserve both participant and object when a request is phrased from
// the customer's perspective ("where can I get ... at ...?") but the
// source describes the provider's action ("... issues ... at ...").
pub(in super::super) struct Service {
    actor: String,
    action: Action,
    object: String,
}

enum Action {
    Return,
    Sale,
    Issue,
    Receive,
    Find,
    Report,
    Earn,
    Donation,
    FileType,
}

impl Service {
    pub(super) fn parse(question: &str) -> Option<Self> {
        let make = |actor: &str, action, object: &str| {
            (!actor.is_empty() && !object.is_empty()).then(|| Self {
                actor: noun(actor),
                action,
                object: noun(object),
            })
        };
        if let Some(body) = question
            .strip_prefix("when does ")
            .or_else(|| question.strip_prefix("when do "))
        {
            let (actor, item) = body.split_once(" return ")?;
            return make(actor, Action::Return, item);
        }
        if let Some(body) = question
            .strip_prefix("where will ")
            .or_else(|| question.strip_prefix("where does "))
        {
            let (actor, item) = body.split_once(" sell ")?;
            return make(
                actor,
                Action::Sale,
                item.strip_prefix("its ").unwrap_or(item),
            );
        }
        for prefix in [
            "where do i ",
            "where can i ",
            "where should i ",
            "where can we ",
        ] {
            if let Some(rest) = question.strip_prefix(prefix) {
                let (request, site) = rest.rsplit_once(" at ")?;
                for (verb, action) in [
                    ("get ", Action::Issue),
                    ("obtain ", Action::Issue),
                    ("collect ", Action::Issue),
                    ("pick up ", Action::Issue),
                    ("drop off ", Action::Receive),
                    ("donate ", Action::Receive),
                    ("hand in ", Action::Receive),
                ] {
                    if let Some(item) = request.strip_prefix(verb) {
                        return make(site, action, item);
                    }
                }
            }
        }
        if let Some(rest) = question
            .strip_prefix("when can i donate ")
            .or_else(|| question.strip_prefix("when can we donate "))
        {
            let (item, site) = rest.rsplit_once(" to ")?;
            return make(site, Action::Donation, item);
        }
        for prefix in [
            "which file format does ",
            "what file format does ",
            "what format does ",
        ] {
            if let Some(rest) = question.strip_prefix(prefix) {
                let (site, work) = rest.split_once(" accept for ")?;
                return make(site, Action::FileType, work);
            }
        }
        for prefix in [
            "what type of file can i send ",
            "what kind of file can i send ",
            "which file format can i send ",
        ] {
            if let Some(rest) = question.strip_prefix(prefix) {
                let (site, work) = rest.rsplit_once(" for ")?;
                return make(site, Action::FileType, work);
            }
        }
        if let Some(rest) = question.strip_prefix("where did ") {
            let (actor, item) = rest
                .split_once(" discover ")
                .or_else(|| rest.split_once(" find "))?;
            return make(actor, Action::Find, item);
        }
        if let Some(rest) = question
            .strip_prefix("who should ")
            .or_else(|| question.strip_prefix("who can "))
        {
            let (actor, issue) = rest
                .split_once(" contact about ")
                .or_else(|| rest.split_once(" notify about "))?;
            return make(actor, Action::Report, issue);
        }
        if let Some(rest) = question
            .strip_prefix("how much do ")
            .or_else(|| question.strip_prefix("how much does "))
        {
            let (actor, task) = rest
                .split_once(" earn for ")
                .or_else(|| rest.split_once(" get paid for "))?;
            return make(actor, Action::Earn, task);
        }
        None
    }

    pub(super) fn matches(&self, text: &str) -> bool {
        let verbs: &[&str] = match self.action {
            Action::Return => &[" sends ", " send ", " ships ", " ship "],
            Action::Sale => &[" moved its ", " relocated its ", " is moving its "],
            Action::Issue => &[" issues ", " issue ", " distributes ", " distribute "],
            Action::Receive => &[" accepts ", " accept ", " collects ", " collect "],
            Action::Find => &[" found ", " discovered "],
            Action::Report => &[" report ", " reports ", " should report ", " must report "],
            Action::Earn => &[" pays ", " pay "],
            Action::Donation | Action::FileType => &[" accepts ", " accept "],
        };
        verbs.iter().any(|verb| {
            let Some((actor, rest)) = text.split_once(verb) else {
                return false;
            };
            if matches!(self.action, Action::Earn) {
                // The payee must immediately precede the money literal.
                // Only inspect its last two possible boundaries (e.g.
                // "five dollars", "$5") to keep the matching work linear.
                let Some((payment, task)) = rest.split_once(" for ") else {
                    return false;
                };
                let task = task
                    .strip_prefix("each ")
                    .or_else(|| task.strip_prefix("every "))
                    .unwrap_or(task);
                return noun(task) == self.object
                    && payment.rmatch_indices(' ').take(2).any(|(i, _)| {
                        is_money(&payment[i + 1..]) && noun(&payment[..i]) == self.actor
                    });
            }
            if noun(actor) != self.actor {
                return false;
            }
            if matches!(self.action, Action::Return) {
                return rest.split_once(" back ").is_some_and(|(item, schedule)| {
                    noun(item) == self.object
                        && guard::schedule(schedule, &BTreeSet::new())
                        && has_number_or_time(schedule, &BTreeSet::new(), true)
                });
            }
            if matches!(self.action, Action::Sale) {
                return rest.split_once(" sale to ").is_some_and(|(item, site)| {
                    noun(item) == self.object
                        && site.starts_with("the ")
                        && guard::location(&format!("to {site}"), &BTreeSet::new())
                });
            }
            if matches!(self.action, Action::FileType) {
                // Require an explicitly assigned format, not a policy
                // that talks about converting the file after acceptance.
                let Some((work, file)) = rest.split_once(" in ") else {
                    return false;
                };
                let file = file.strip_suffix(" format").unwrap_or(file);
                return matches!(
                    file,
                    "pdf"
                        | "svg"
                        | "doc"
                        | "docx"
                        | "png"
                        | "jpg"
                        | "jpeg"
                        | "tiff"
                        | "gif"
                        | "csv"
                        | "txt"
                        | "webp"
                        | "rtf"
                        | "xls"
                        | "xlsx"
                        | "mp3"
                        | "mp4"
                        | "wav"
                ) && (noun(work) == self.object
                    || work
                        .strip_suffix(" artwork")
                        .or_else(|| work.strip_suffix(" files"))
                        .is_some_and(|base| noun(base) == self.object));
            }
            if matches!(self.action, Action::Donation) {
                return [" on ", " at ", " from ", " every "].iter().any(|cue| {
                    let Some((gift, time)) = rest.split_once(cue) else {
                        return false;
                    };
                    let item = gift
                        .strip_suffix(" donations")
                        .or_else(|| gift.strip_prefix("donations of "))
                        .or_else(|| gift.strip_prefix("donated "));
                    item.is_some_and(|item| noun(item) == self.object)
                        && has_number_or_time(&format!("{cue}{time}"), &BTreeSet::new(), true)
                });
            }
            if matches!(self.action, Action::Report) {
                return rest.split_once(" to ").is_some_and(|(topic, recipient)| {
                    noun(topic) == self.object && guard::recipient_role(recipient)
                });
            }
            [
                " at ",
                " in ",
                " on ",
                " beside ",
                " behind ",
                " near ",
                " outside ",
                " inside ",
                " under ",
            ]
            .iter()
            .any(|prep| {
                let Some((item, place)) = rest.split_once(prep) else {
                    return false;
                };
                let same_item = noun(item) == self.object
                    || match self.action {
                        Action::Receive => item
                            .strip_prefix("donated ")
                            .is_some_and(|i| noun(i) == self.object),
                        Action::Issue => {
                            self.object
                                .split_once(" for ")
                                .is_some_and(|(access, asset)| {
                                    matches!(
                                        access,
                                        "key" | "pass" | "card" | "ticket" | "token" | "permit"
                                    ) && noun(item) == format!("{} {access}", noun(asset))
                                })
                        }
                        _ => false,
                    };
                same_item
                    && place.starts_with("the ")
                    && !place.contains(" of ")
                    && guard::location(&format!("{} {place}", prep.trim()), &BTreeSet::new())
            })
        })
    }
}
