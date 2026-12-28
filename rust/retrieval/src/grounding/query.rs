//! Recognize a limited set of question forms. Remove the interrogative
//! phrase only when its constraint is enforced independently below.
mod actor;
mod binding;
mod duration;
mod forms;
mod frames;
mod nominal;
mod phrasing;
mod price;
mod quantity;
mod relation;
mod scope;
mod slots;
mod transfer;
use super::guard;
use super::lexicon::{keywords, lemma, repair_anchor};
use super::{amount, has_clock, has_number_or_time, is_number};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Eq, PartialEq)]
enum Detail {
    Any,
    Amount,
    PaymentMethod,
    RateUnit,
    Contents,
    Notification,
    Temperature,
    Count,
    Repetitions,
    Identifier,
    Duration,
    Time,
    Clock,
    Place,
    Color,
    Size,
    Frequency,
    Person,
    Recipient,
    Cause,
    Reason,
    Method,
}

// Preserve the existing multi-extract behavior for generic questions.
// Once either path supplies a specific field, conflicting candidates must
// invalidate it regardless of which candidate was ranked first.
#[derive(Default)]
pub(super) struct Claims {
    first: Option<String>,
    different: bool,
    specific: bool,
}

pub(super) struct Question {
    pub required: BTreeSet<String>,
    frame: Option<frames::Frame>,
    kind: Detail,
    question: String,
    selection: Option<String>,
    ordered: Vec<String>,
    target: BTreeSet<String>,
    predicate: Option<String>,
    period: bool,
    rate_units: BTreeSet<String>,
    // Subject and predicate around a CJK question marker. Both must occur
    // in order. Script bigrams are only used by candidate retrieval.
    enclosing: Option<(String, String)>,
}

#[rustfmt::skip]
const UNCONFIRMED: &[&str] = &[
    "suppose", "supposing", "imagine", "assuming", "hypothetically", "presumably", "perhaps",
    "maybe", "reportedly", "apparently", "allegedly", "alleges", "suggest", "suggests", "deny",
    "denies", "denied", "doubt", "doubts", "doubted", "believe", "believes", "believed", "rumours",
    "rumors", "rumoured", "rumored", "possibly", "probably", "potentially", "ostensibly",
];

impl Question {
    pub fn parse(question: &str) -> Self {
        let normalized = phrasing::normalize(question);
        let text = normalized.as_str();
        if let Some((topic, action)) = text.split_once("何時") {
            return Self::time_slot(topic, action.trim_end_matches('か'));
        }
        for end in ["是几点", "为几点", "是幾點", "為幾點"] {
            if let Some(subject) = text.strip_suffix(end) {
                return Self::time_slot(subject, "");
            }
        }

        let (kind, mut required, head) = forms::subject(text);
        let kind = forms::value_kind(text, kind, &mut required);
        let (kind, period) = forms::scope(text, &head, kind, &mut required);
        let (kind, selection) = forms::selection(text, &head, kind, &mut required);
        let target = forms::target(&head, kind, &required);
        let ordered =
            if text.starts_with("does ") || text.starts_with("do ") || text.starts_with("did ") {
                guard::ordered(text)
            } else if let Some(body) = text
                .strip_prefix("when does ")
                .or_else(|| text.strip_prefix("when do "))
                .or_else(|| text.strip_prefix("when did "))
            {
                // A date for B sending something to A does not say when
                // A sends it to B. Bind the sender before the active verb.
                ["send", "return", "deliver", "give", "lend", "ship", "pay"]
                    .iter()
                    .find_map(|verb| {
                        body.split_once(&format!(" {verb} "))
                            .map(|(actor, _)| guard::ordered(&format!("{actor} {verb}")))
                    })
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
        let predicate = text
            .strip_prefix("who ")
            .filter(|q| {
                !q.split_whitespace()
                    .next()
                    .is_some_and(|w| matches!(w, "should" | "could" | "would"))
            })
            .and_then(|body| {
                body.split_whitespace()
                    .find(|w| !matches!(*w, "must" | "can" | "should" | "will"))
            })
            .filter(|w| !matches!(*w, "is" | "are" | "was" | "were" | "does" | "do" | "did"))
            .map(|w| lemma(w).to_owned());
        Self {
            frame: frames::Frame::parse(text),
            question: text.to_owned(),
            rate_units: if kind == Detail::Amount {
                guard::rate_units(text)
            } else {
                BTreeSet::new()
            },
            period,
            predicate,
            target,
            selection,
            ordered,
            kind,
            required,
            enclosing: None,
        }
    }

    fn time_slot(subject: &str, action: &str) -> Self {
        let required = keywords(subject);
        Self {
            frame: None,
            question: String::new(),
            rate_units: BTreeSet::new(),
            period: false,
            predicate: None,
            target: BTreeSet::new(),
            selection: None,
            ordered: Vec::new(),
            kind: Detail::Time,
            required,
            enclosing: Some((subject.into(), action.into())),
        }
    }

    // These errors also affect the older keyword path. Reject them
    // before either path can accept the same sentence.
    pub fn incompatible(&self, question: &str, lower: &str) -> bool {
        binding::incompatible(self, question, lower)
            || duration::unsupported(question, lower)
            || actor::incompatible(question, lower)
            || price::incompatible(question, lower)
            || quantity::reversed(question, lower)
            || slots::incompatible(question, lower)
            || lower
                .split_whitespace()
                .any(|word| UNCONFIRMED.contains(&word.trim_matches([',', '.'])))
    }

    /// An alternative must match the complete relation, including its
    /// arguments. Ranking and the number of shared words are insufficient.
    pub fn aligned(&self, question: &str, sentence: &str, lower: &str) -> bool {
        if self.enclosing.is_some() || question.len() > 256 || sentence.len() > 384 {
            return false;
        }
        // A previous period is evidence only for a past count explicitly
        // scoped to that same period. Keep all guards on the assertion.
        if let Some((period, clause)) = lower.split_once(", ") {
            if period.starts_with("last ")
                && question.starts_with("how many ")
                && question.contains(" did ")
                && question
                    .trim_end_matches('?')
                    .ends_with(&format!(" {period}"))
                && period.split_whitespace().count() == 2
                && !guard::unsupported(clause)
                && guard::assertion(clause, false)
                && quantity::matches(question, sentence)
            {
                return true;
            }
        }
        if guard::unsupported(lower)
            || !guard::assertion(lower, false)
            || matches!(&self.frame, Some(frames::Frame::Event(event)) if event.incompatible(lower))
        {
            return false;
        }
        if matches!(&self.frame, Some(frames::Frame::Event(event)) if event.reject_fallback(sentence))
        {
            // The fallback rejects a patient preceding the verb. A
            // passive can still prove a named agent and a separate site.
            return question.starts_with("where ")
                && lower.contains(" by ")
                && slots::matches(question.trim_end_matches('?'), sentence);
        }
        binding::effect(&self.question, lower.trim_end_matches(['.', '!'])) == Some(true)
            || duration::matches(question, sentence)
            || nominal::matches(question, sentence, lower)
            || transfer::matches(question, sentence, lower)
            || actor::matches(question, sentence)
            || price::matches(question, lower)
            || quantity::matches(question, sentence)
            || slots::matches(question.trim_end_matches('?'), sentence)
            || scope::matches(question, sentence, lower)
    }

    pub fn words_in(&self, sentence: &str) -> BTreeSet<String> {
        if let Some((topic, action)) = &self.enclosing {
            let Some(tail) = sentence.strip_prefix(topic) else {
                return BTreeSet::new();
            };
            let value = if action.is_empty() {
                tail
            } else if let Some((value, _)) = tail.split_once(action) {
                value
            } else {
                return BTreeSet::new();
            };
            if topic.chars().count() >= 2
                && value.contains(['時', '点', '點'])
                && value
                    .contains(|c: char| c.is_ascii_digit() || "一二三四五六七八九十".contains(c))
            {
                let mut words = self.required.clone();
                words.insert("#time".into());
                return words;
            }
            return BTreeSet::new();
        }
        if matches!(&self.frame, Some(frames::Frame::Event(event)) if event.incompatible(&sentence.to_lowercase()))
        {
            return BTreeSet::new();
        }
        let mut words = keywords(sentence);
        if self
            .frame
            .as_ref()
            .is_some_and(|frame| frame.matches(sentence))
        {
            words.extend(self.required.iter().cloned());
            words.insert("#frame".to_owned());
            return words;
        }
        if matches!(self.frame, Some(frames::Frame::Location(_)))
            || matches!(&self.frame, Some(frames::Frame::Event(event)) if event.reject_fallback(sentence))
        {
            return BTreeSet::new();
        }
        relation::align(
            self.kind,
            sentence,
            self.selection.as_deref(),
            &self.required,
            &mut words,
        );
        repair_anchor(sentence, &self.required, words, &self.question)
    }

    pub fn detail(&self, sentence: &str) -> bool {
        use Detail::*;
        let text = sentence.to_lowercase();
        if guard::unsupported(&text)
            || slots::requires_binding(&self.question, &text)
            || nominal::requires_binding(&self.question, &text)
            || self.kind == Time
                && self.required.contains("close")
                && !self.question.contains(" closed ")
                && (text.contains(" is closed ") || text.contains(" are closed "))
            || matches!(
                self.kind,
                Time | Clock | Temperature | PaymentMethod | Recipient
            ) && text.contains(" may ")
                && !text.split_once(" may ").is_some_and(|(pre, post)| {
                    pre.ends_with("in")
                        || pre.ends_with("on")
                        || is_number(pre.split_whitespace().last().unwrap_or(""))
                        || is_number(post.split_whitespace().next().unwrap_or(""))
                })
        {
            return false;
        }
        if self.enclosing.is_some() {
            return true;
        }
        if self
            .frame
            .as_ref()
            .is_some_and(|frame| frame.matches(&text))
        {
            return guard::assertion(&text, false);
        }
        // A question spanning several unrelated clauses cannot borrow a
        // quantity from a different subject in the same sentence.
        let scoped = [
            "under ",
            "in ",
            "on ",
            "for ",
            "to ",
            "during ",
            "according to ",
            "pour ",
            "au ",
            "dans ",
            "à ",
            "para ",
            "en ",
            "für ",
        ]
        .iter()
        .any(|prefix| text.starts_with(prefix));
        let text = if scoped {
            if let Some((scope, claim)) = text.split_once(", ") {
                if scope.split_whitespace().count() <= 12
                    && amount(scope).is_none()
                    && !scope.contains(" is ")
                    && !self.required.is_disjoint(&keywords(claim))
                {
                    format!("{scope} {claim}")
                } else {
                    text
                }
            } else {
                text
            }
        } else {
            text
        };
        text.split(" and ")
            .flat_map(|s| s.split(" but "))
            .flat_map(|s| s.split(" while "))
            // A number in a relative clause can describe a different
            // predicate ("renew a loan that expired twice").
            .flat_map(|s| s.split(" that "))
            .flat_map(|s| s.split(" which "))
            .flat_map(|s| s.split(", "))
            .any(|clause| {
                if clause.len() != text.len() && !self.required.is_subset(&self.words_in(clause)) {
                    return false;
                }
                if !guard::assertion(clause, self.kind == Reason)
                    || self.period && !guard::period(clause, &self.required)
                    || matches!(self.kind, Clock | Time) && !guard::schedule(clause, &self.required)
                    || matches!(self.kind, Clock | Time)
                        && self.required.contains("put")
                        && self.required.contains("out")
                        && !clause.contains("must be out by ")
                        && !keywords(clause).contains("put")
                    || !guard::in_order(clause, &self.ordered)
                    || self
                        .selection
                        .as_ref()
                        .is_some_and(|target| !guard::selection(clause, target, &self.required))
                {
                    return false;
                }
                match self.kind {
                    Any => true,
                    Temperature => guard::temperature(clause, &self.required),
                    RateUnit => guard::pricing_unit(clause),
                    Contents => guard::contents(clause, &self.required),
                    Notification => guard::notification(clause, &self.question),
                    PaymentMethod => guard::payment_method(clause, &self.required),
                    Method => {
                        [
                            " par ",
                            " by ",
                            " use ",
                            " via ",
                            " through ",
                            " using ",
                            " pour ",
                            " with ",
                        ]
                        .iter()
                        .any(|cue| clause.contains(cue))
                            || clause.starts_with("to ")
                            || clause.starts_with("use ")
                            || clause.starts_with("press ")
                            || clause.starts_with("select ")
                    }
                    Cause => [
                        " when ",
                        " whenever ",
                        " due to ",
                        " caused by ",
                        " because ",
                        " triggered by ",
                    ]
                    .iter()
                    .any(|cue| clause.contains(cue)),
                    Reason => {
                        [
                            " because ",
                            " due to ",
                            " indicates ",
                            " means ",
                            " caused by ",
                            " signals ",
                            " parce que ",
                            " porque ",
                            " weil ",
                        ]
                        .iter()
                        .any(|cue| clause.contains(cue))
                            || guard::cause(clause, &self.required)
                    }
                    Person => has_actor(clause, &self.required, self.predicate.as_deref()),
                    Recipient => guard::recipient(clause, &self.required),
                    Clock => has_clock(clause) && guard::route(clause, &self.question),
                    Place => guard::location(clause, &self.required),
                    Identifier => guard::identifier(clause),
                    Repetitions => guard::repetitions(clause),
                    Count => guard::count(clause, &self.target),
                    Size => {
                        guard::modifier(clause, &self.target, |word| {
                            [
                                "small", "medium", "large", "xs", "s", "m", "l", "xl", "xxl",
                                "xxxl",
                            ]
                            .contains(&word)
                        }) || clause.split_once(" size ").is_some_and(|(_, s)| {
                            s.split_whitespace()
                                .next()
                                .is_some_and(|id| id.contains(|c: char| c.is_ascii_digit()))
                        })
                    }
                    Frequency => guard::frequency(clause, &self.required),
                    Color => guard::modifier(clause, &self.target, color),
                    Amount => {
                        guard::priced(clause, &self.required)
                            && guard::rate_supported(clause, &self.rate_units)
                            && if self.required.contains("give") && self.required.contains("back")
                                || self.required.contains("refund") && clause.contains(" give")
                            {
                                super::values::refund(clause, &self.required)
                            } else {
                                amount(clause).is_some()
                            }
                    }
                    Duration | Time => {
                        has_number_or_time(clause, &self.required, self.kind == Time)
                    }
                }
            })
    }

    /// Absent an unambiguous answer, abstain rather than choosing between
    /// competing statements using only the retrieval score.
    pub fn conflicts(&self, aligned: bool, text: &str, claims: &mut Claims) -> bool {
        claims.specific |= aligned || !matches!(self.kind, Detail::Any) || self.frame.is_some();
        let lower = text.to_lowercase();
        let value = if self.kind == Detail::Amount {
            amount(&lower).unwrap_or(lower)
        } else {
            lower
                .strip_prefix("the ")
                .unwrap_or(&lower)
                .trim_end_matches(['.', '!', ';'])
                .to_owned()
        };
        if let Some(prior) = &claims.first {
            claims.different |= *prior != value;
        } else {
            claims.first = Some(value);
        }
        claims.specific && claims.different
    }
}

/// A passive schedule or location is not an answer to "who". Require
/// some actor outside the query. A time after "by" is a deadline.
fn has_actor(clause: &str, required: &BTreeSet<String>, predicate: Option<&str>) -> bool {
    let actor_words = |candidate: &str| {
        keywords(candidate).difference(required).any(|w| {
            w.chars().all(char::is_alphabetic)
                && w.len() >= 2
                && !is_number(w)
                && ![
                    "at",
                    "by",
                    "through",
                    "under",
                    "every",
                    "will",
                    "shall",
                    "must",
                    "following",
                ]
                .contains(&w.as_str())
        }) && !has_number_or_time(candidate, required, true)
    };
    if let Some((_, agent)) = clause.split_once(" by ") {
        if !agent.split_whitespace().next().is_some_and(guard::channel) && actor_words(agent) {
            return true;
        }
        // For "Smith pays by Friday" the actor still precedes the
        // active verb. Passive clauses are excluded below.
    }
    let mut words = clause.split_whitespace().peekable();
    while let Some(word) = words.next() {
        if matches!(word, "is" | "are" | "was" | "were" | "be" | "been") {
            let next = words.peek().copied().unwrap_or("");
            // A word split by the scanner may still have its passive suffix.
            if next.trim_end_matches('.').ends_with("ed")
                || words
                    .clone()
                    .nth(1)
                    .is_some_and(|w| w.trim_end_matches('.').ends_with("ed"))
                || matches!(
                    next,
                    "being"
                        | "due"
                        | "held"
                        | "open"
                        | "closed"
                        | "known"
                        | "available"
                        | "anonymized"
                )
            {
                return false;
            }
        }
    }
    if let Some(verb) = predicate {
        if let Some((idx, _)) = clause.split_whitespace().enumerate().find(|(_, w)| {
            lemma(w.trim_end_matches('.')) == verb
                && !matches!(
                    w.trim_end_matches('.'),
                    "payment" | "payments" | "approval" | "requirement" | "requirements"
                )
        }) {
            // A time may modify an actor ("the morning coordinator").
            // The final noun must itself be a new, non-temporal anchor.
            let subject = clause.split_whitespace().take(idx);
            return subject.last().is_some_and(actor_words);
        }
        return false;
    }
    actor_words(clause)
}

#[rustfmt::skip]
const COLORS: &[&str] = &[
    "red", "orange", "yellow", "green", "blue", "purple", "pink", "brown", "grey", "gray", "black",
    "white", "amber", "silver", "gold", "violet", "cyan", "charcoal", "teal", "navy", "scarlet",
    "ivory", "beige", "maroon", "magenta", "lime", "olive", "indigo", "tan", "turquoise",
];

fn color(word: &str) -> bool {
    COLORS.contains(&word)
}
