//! Syntactic checks independent of retrieval score. A new word in a
//! matching clause is not, by itself, a value for the requested field.
use super::lexicon::{keywords, lemma};
use super::{has_clock, has_number_or_time, is_number};
use std::collections::BTreeSet;

pub(super) fn unsupported(text: &str) -> bool {
    // A bound is affirmative evidence. Exempt only the operator, so a
    // second negation elsewhere in the sentence still disqualifies it.
    let normalized = text
        .replace(['(', ')'], " ")
        .replace("not more than ", "at most ")
        .replace("no more than ", "at most ")
        .replace("no later than ", "by ")
        .replace("no less than ", "at least ");
    let words = normalized
        .split_whitespace()
        .map(|w| w.trim_matches(['.', ',', ';', '!', ':']));
    if words.clone().any(|word| {
        [
            "not",
            "whether",
            "unless",
            "if",
            "none",
            "hypothetical",
            "previously",
            "superseded",
            "obsolete",
            "disputed",
            "never",
            "unknown",
            "unavailable",
            "undisclosed",
            "unspecified",
            "unconfirmed",
            "pending",
            "formerly",
            "tentative",
            "tentatively",
            "proposed",
            "might",
            "tbd",
            "tbc",
            "n/a",
        ]
        .contains(&word)
            || word.ends_with("n't")
            || word.ends_with("n’t")
    }) {
        return true;
    }
    if words
        .clone()
        .zip(words.skip(1))
        .any(|(word, next)| match word {
            "no" => !matches!(
                next.trim_end_matches(['.', ',']),
                "cost" | "fee" | "charge" | "additional" | "extra"
            ),
            "last" => matches!(
                next.trim_end_matches(['.', ',']),
                "summer"
                    | "winter"
                    | "spring"
                    | "autumn"
                    | "fall"
                    | "month"
                    | "year"
                    | "week"
                    | "quarter"
            ),
            _ => false,
        })
    {
        return true;
    }
    [
        "to be determined",
        "under review",
        "under discussion",
        "to be confirmed",
        "no longer",
        "before the increase",
        "before the change",
        "has since changed",
        "was renewed",
        "expires soon",
        "moved from ",
        "used to be",
        "has yet to",
        "nicht angegeben",
        "no especificado",
        "non précisé",
        "non indiqué",
    ]
    .iter()
    .any(|phrase| text.contains(phrase))
}

/// A number has to quantify a requested noun. This excludes dates, prices,
/// incidental durations and cross-references like "see page 5".
pub(super) fn count(clause: &str, required: &BTreeSet<String>) -> bool {
    let mut words = clause.split_whitespace().peekable();
    while let Some(word) = words.next() {
        let word = word.trim_matches(['.', ',', ';']);
        if !is_number(word) || required.contains(word) {
            continue;
        }
        if let Some(next) = words.peek() {
            let noun = next.trim_end_matches(['.', ',', ';', '!']);
            if required.contains(lemma(noun)) {
                return true;
            }
        } else if clause.contains(": ") || clause.contains(" total is ") {
            return true;
        }
    }
    false
}

pub(super) fn identifier(clause: &str) -> bool {
    let mut words = clause.split_whitespace();
    while let Some(word) = words.next() {
        if matches!(
            word.trim_end_matches(':'),
            "code" | "number" | "reference" | "id"
        ) {
            let mut next = words.next().unwrap_or_default();
            if matches!(next, "is" | "was" | "=" | ":") {
                next = words.next().unwrap_or_default();
            }
            // A length or format description is not the identifier.
            let value = next.trim_end_matches(['.', ',', ';']);
            if value.contains(|c: char| c.is_ascii_digit())
                && !["-digit", "-character", "-digits", "-characters"]
                    .iter()
                    .any(|suffix| value.ends_with(suffix))
                && !words.next().is_some_and(|unit| {
                    matches!(
                        unit.trim_end_matches('.'),
                        "digit"
                            | "digits"
                            | "character"
                            | "characters"
                            | "letters"
                            | "bytes"
                            | "is"
                            | "was"
                            | "has"
                            | "must"
                            | "will"
                    )
                })
            {
                return true;
            }
        }
    }
    false
}

/// "Does A pay B?" must not retrieve "B pays A". For an active English
/// yes/no question the order of the subject, verb and object survives.
pub(super) fn ordered(question: &str) -> Vec<String> {
    question
        .split_whitespace()
        .filter(|w| !matches!(*w, "a" | "an" | "the" | "do" | "does" | "did"))
        .map(|w| lemma(w.trim_end_matches(['?', '.', ',', '!'])))
        .map(str::to_owned)
        .collect()
}

pub(super) fn in_order(clause: &str, expected: &[String]) -> bool {
    if expected.is_empty() {
        return true;
    }
    let words = clause
        .split_whitespace()
        .filter(|w| {
            ![
                "a", "an", "the", "do", "does", "did", "must", "will", "can", "shall",
            ]
            .contains(w)
        })
        .map(|w| lemma(w.trim_end_matches(['.', ',', ';', '!'])))
        .collect::<Vec<_>>();
    words.windows(expected.len()).any(|part| part == expected)
}

pub(super) fn channel(word: &str) -> bool {
    matches!(
        word.trim_end_matches(['.', ',', ';']),
        "email"
            | "e-mail"
            | "post"
            | "mail"
            | "fax"
            | "phone"
            | "telephone"
            | "text"
            | "sms"
            | "courier"
            | "hand"
    )
}

/// A recipient must follow the instruction. "Report X to avoid a fine"
/// expresses a purpose, and "by Friday" or "by email" gives no recipient.
pub(super) fn recipient(clause: &str, required: &BTreeSet<String>) -> bool {
    let Some((instruction, recipient)) = clause.split_once(" to ") else {
        return false;
    };
    let passive =
        instruction.ends_with(" must be reported") || instruction.ends_with(" should be reported");
    if !required.is_subset(&keywords(instruction))
        || !passive
            && ![
                "report ",
                "you must report ",
                "you should report ",
                "you can report ",
            ]
            .iter()
            .any(|p| instruction.starts_with(p))
    {
        return false;
    }
    recipient_role(recipient)
}

pub(super) fn recipient_role(recipient: &str) -> bool {
    let mut recipient = recipient
        .split_whitespace()
        .take_while(|w| {
            !matches!(
                w.trim_end_matches(['.', ',', ';', '!']),
                "by" | "for"
                    | "at"
                    | "on"
                    | "of"
                    | "from"
                    | "before"
                    | "after"
                    | "in"
                    | "via"
                    | "within"
                    | "immediately"
                    | "promptly"
                    | "directly"
            )
        })
        .peekable();
    if !matches!(
        recipient.peek(),
        Some(&"the" | &"a" | &"an" | &"your" | &"our")
    ) {
        return false;
    }
    // Require the head noun to identify a recipient. An "office mailbox"
    // or a "security portal" only describes a reporting channel.
    recipient.last().is_some_and(|w| {
        matches!(
            lemma(w.trim_end_matches(['.', ',', ';', '!'])),
            "police"
                | "client"
                | "supervisor"
                | "manager"
                | "coordinator"
                | "operator"
                | "officer"
                | "director"
                | "administrator"
                | "team"
                | "department"
                | "security"
                | "staff"
                | "member"
                | "reception"
                | "office"
                | "desk"
                | "agent"
                | "representative"
                | "superintendent"
                | "hotline"
        )
    })
}

pub(super) fn temperature(clause: &str, required: &BTreeSet<String>) -> bool {
    let mut words = clause
        .split_whitespace()
        .map(|w| w.trim_end_matches(['.', ',', ';', '!']))
        .peekable();
    // "Reaches full speed at 40°C" gives a condition, not a peak.
    if required.contains("reach") {
        if !words.any(|w| lemma(w) == "reach") {
            return false;
        }
        while matches!(
            words.peek(),
            Some(
                &"a" | &"the"
                    | &"peak"
                    | &"maximum"
                    | &"temperature"
                    | &"of"
                    | &"up"
                    | &"to"
                    | &"about"
                    | &"approximately"
            )
        ) {
            words.next();
        }
    }
    while let Some(word) = words.next() {
        let number = |s: &str| is_number(s) || s.parse::<f64>().is_ok_and(f64::is_finite);
        if let Some((value, unit)) = word.split_once('°') {
            if number(value) && matches!(unit, "c" | "f") {
                return true;
            }
        }
        if number(word)
            && (matches!(
                words.peek(),
                Some(&"°c" | &"°f" | &"kelvin" | &"celsius" | &"fahrenheit")
            ) || matches!(words.peek(), Some(&"degree" | &"degrees"))
                && matches!(
                    words.clone().nth(1),
                    Some("celsius" | "fahrenheit" | "c" | "f")
                ))
        {
            return true;
        }
        if required.contains("reach") {
            return false;
        }
    }
    false
}

/// Bind the accepted object to the merchant. Complaints about payments
/// and payment receipts are different objects even when they name a card.
pub(super) fn payment_method(clause: &str, required: &BTreeSet<String>) -> bool {
    let clause = clause.trim_end_matches(['.', ',', ';', '!']);
    if clause.contains(" used to ") || clause.contains(" stopped ") {
        return false;
    }
    let (merchant, method) = if let Some((merchant, method)) = clause
        .split_once(" accepts ")
        .or_else(|| clause.split_once(" accept "))
    {
        (merchant, method)
    } else if let Some((method, merchant)) = clause
        .strip_prefix("we take ")
        .and_then(|s| s.split_once(" at "))
    {
        (merchant, method)
    } else if let Some((method, merchant)) = clause.split_once(" are accepted") {
        (merchant, method)
    } else {
        return false;
    };
    let mut subject = keywords(merchant);
    if subject.contains("outdoor") {
        subject.insert("outside".into());
    }
    if !required
        .iter()
        .all(|k| matches!(k.as_str(), "pay" | "accept") || subject.contains(k))
    {
        return false;
    }
    let method = method
        .strip_suffix(" only")
        .or_else(|| method.strip_prefix("only "))
        .unwrap_or(method);
    let method = method
        .strip_prefix("payment by ")
        .or_else(|| method.strip_prefix("payments by "))
        .or_else(|| method.strip_suffix(" payments"))
        .or_else(|| method.strip_suffix(" payment"))
        .unwrap_or(method);
    matches!(
        method,
        "cash"
            | "card"
            | "cards"
            | "cheque"
            | "cheques"
            | "paypal"
            | "contactless"
            | "bank transfer"
            | "direct debit"
            | "credit card"
            | "debit card"
            | "credit cards"
            | "debit cards"
    )
}

pub(super) fn schedule(clause: &str, required: &BTreeSet<String>) -> bool {
    // A billing department's opening hours give no billing schedule.
    if required.contains("billing") {
        let mut words = clause.split_whitespace();
        if words.any(|w| w == "billing") {
            const CUES: &[&str] = &[
                "is", "on", "for", "at", "occurs", "takes", "starts", "begins", "every", "each",
                "will", "runs", "date", "cycle",
            ];
            if words
                .next()
                .is_some_and(|w| !CUES.contains(&w) && !required.contains(lemma(w)))
            {
                return false;
            }
        }
    }
    // An obligation after a closing time does not establish a deadline.
    if required.contains("deadline")
        && (clause.contains(" after ") || clause.contains(" starting "))
        && ![" within ", " due ", "deadline ", " before "]
            .iter()
            .any(|cue| clause.contains(cue))
        && !clause.split_once(" by ").is_some_and(|(_, tail)| {
            !tail.split_whitespace().next().is_some_and(channel)
                && has_number_or_time(tail, required, true)
        })
    {
        return false;
    }
    true
}

/// A timetable mentioning both stations can describe the reverse trip.
/// Match each named endpoint immediately after its requested preposition.
pub(super) fn route(clause: &str, question: &str) -> bool {
    if !question.starts_with("what time is the first ")
        && !question.starts_with("what time is the last ")
    {
        return true;
    }
    let order = if question.starts_with("what time is the first ") {
        "first"
    } else {
        "last"
    };
    let mut seen_order = false;
    for word in clause.split_whitespace() {
        seen_order |= word == order;
        match lemma(word.trim_end_matches(['.', ','])) {
            "cancel" => return false,
            "arrive" if !question.contains("arriv") => return false,
            "rail" | "bus" | "boat" | "sailing" | "ferry" | "tram" if !seen_order => return false,
            _ => {}
        }
    }
    for preposition in [" from ", " to "] {
        let Some((_, endpoint)) = question.split_once(preposition) else {
            continue;
        };
        let mut names = endpoint
            .split_whitespace()
            .take_while(|w| !matches!(*w, "to" | "from" | "on" | "at" | "via" | "during"));
        let Some((_, place)) = clause.split_once(preposition) else {
            return false;
        };
        let mut place = place.split_whitespace().peekable();
        if !names.all(|name| {
            place
                .next()
                .is_some_and(|word| word.trim_end_matches(['.', ',']) == name)
        }) {
            return false;
        }
        // A facility label may follow its place name, but a directional
        // qualifier can identify a different station ("East Bay West").
        place.next_if(|w| {
            matches!(
                w.trim_end_matches(['.', ',']),
                "pier" | "station" | "terminal" | "airport" | "port"
            )
        });
        if place.next().is_some_and(|word| {
            ![
                "from", "to", "on", "at", "via", "during", "is", "was", "will", "leaves",
                "departs", "runs", "sails", "every", "each", "daily",
            ]
            .contains(&word)
        }) {
            return false;
        }
    }
    true
}

pub(super) fn location(clause: &str, required: &BTreeSet<String>) -> bool {
    // A place can be identified by a predicate noun in a direct
    // statement, e.g. "the meeting point is the main entrance".
    if let Some((subject, place)) = clause.split_once(" is the ") {
        if subject.split_whitespace().last().is_some_and(|head| {
            matches!(
                head,
                "location" | "place" | "point" | "address" | "destination" | "venue" | "site"
            )
        }) && !keywords(place).is_subset(required)
            && !has_number_or_time(place, required, true)
            && !place.contains(" of ")
            && place.split_whitespace().count() <= 6
        {
            return true;
        }
    }
    let mut words = clause.split_whitespace().peekable();
    while let Some(word) = words.next() {
        if matches!(
            word.trim_end_matches('.'),
            "upstairs" | "downstairs" | "outside" | "indoors" | "online"
        ) {
            return true;
        }
        if [
            "in",
            "on",
            "at",
            "from",
            "to",
            "beneath",
            "near",
            "inside",
            "beside",
            "behind",
            "opposite",
            "under",
            "above",
            "via",
            "through",
            "devant",
            "derrière",
            "below",
            "between",
            "by",
            "into",
            "dans",
            "depuis",
            "de",
            "au",
            "à",
            "sur",
            "en",
            "junto",
            "im",
            "am",
            "bei",
            "hinter",
            "vor",
            "unter",
            "neben",
            "zwischen",
            "gegenüber",
            "auf",
            "em",
            "na",
            "nel",
            "nella",
            "al",
            "alla",
        ]
        .contains(&word)
        {
            // Bare "to" often introduces an infinitive, not a place.
            if word == "to"
                && !matches!(words.peek(), Some(&"the" | &"a" | &"an" | &"our" | &"your"))
            {
                continue;
            }
            let mut tail = words.clone().skip_while(|w| {
                matches!(*w, "the" | "a" | "an" | "el" | "la" | "le" | "il" | "les")
            });
            let Some(next) = tail.next() else { break };
            let next = next.trim_matches(['.', ',', ';']);
            // An already named subject ("at the main office") can't
            // supply its own location. A following ID can disambiguate it.
            if is_number(next)
                || has_number_or_time(next, &BTreeSet::new(), true)
                || word == "by" && channel(next)
            {
                continue;
            }
            if !required.contains(lemma(next))
                || tail
                    .next()
                    .is_some_and(|id| is_number(id.trim_end_matches('.')))
            {
                return true;
            }
        }
    }
    false
}

pub(super) fn modifier(clause: &str, required: &BTreeSet<String>, test: fn(&str) -> bool) -> bool {
    let words = clause
        .split_whitespace()
        .map(|w| w.trim_end_matches(['.', ',', ';', '!']))
        .collect::<Vec<_>>();
    words.iter().enumerate().any(|(i, word)| {
        if !test(word) {
            return false;
        }
        let follows = words
            .get(i + 1)
            .is_some_and(|w| required.contains(lemma(w)));
        let predicative = i >= 2
            && matches!(words[i - 1], "is" | "are" | "was" | "were")
            && required.contains(lemma(words[i - 2]));
        follows || predicative
    })
}

pub(super) fn selection(clause: &str, target: &str, required: &BTreeSet<String>) -> bool {
    if target == "way" && required.contains("turn") && direction(clause) {
        return true;
    }
    let mut words = clause.split_whitespace().peekable();
    let mut previous = "";
    while let Some(word) = words.next() {
        if lemma(word.trim_end_matches(['.', ',', ';'])) == target {
            let extra = |w: &str| {
                !keywords(w).is_subset(required)
                    && !matches!(w, "at" | "by" | "from" | "after" | "before" | "every")
            };
            if extra(previous) || words.peek().is_some_and(|w| extra(w.trim_end_matches('.'))) {
                return true;
            }
        }
        previous = word;
    }
    false
}

fn recurring_word(word: &str) -> bool {
    matches!(
        word.trim_matches(['.', ',', ':']),
        "daily"
            | "hourly"
            | "nightly"
            | "weekly"
            | "fortnightly"
            | "monthly"
            | "quarterly"
            | "yearly"
            | "annually"
            | "mondays"
            | "tuesdays"
            | "wednesdays"
            | "thursdays"
            | "fridays"
            | "saturdays"
            | "sundays"
    )
}

/// A parenthetical cadence can qualify the surrounding claim, but a
/// separate assertion inside parentheses must not lend it a schedule.
/// Accept only temporal adjuncts, optionally qualified by a group that
/// the question itself names. Nested parentheses in group names are
/// treated as word separators.
fn cadence_adjunct(group: &str, required: &BTreeSet<String>) -> bool {
    let group = group.trim();
    let cadence = if let Some((cadence, scope)) = group
        .split_once(" only for ")
        .or_else(|| group.split_once(" for "))
    {
        let scope = keywords(scope.trim_end_matches(" only"));
        if scope.is_empty() || !scope.is_subset(required) {
            return false;
        }
        cadence
    } else {
        group
    };
    #[rustfmt::skip]
    const TEMPORAL: &[&str] = &[
        "every", "each", "interval", "intervals", "once", "twice", "times", "a", "an", "per",
        "other", "alternate", "at", "on", "in", "hour", "hours", "day", "days", "night",
        "nights", "week", "weeks", "month", "months", "year", "years", "quarter", "quarters",
        "fortnight", "fortnights", "minute", "minutes", "monday", "tuesday", "wednesday",
        "thursday", "friday", "saturday", "sunday", "weekday", "weekdays", "weekend", "weekends",
        "noon", "midnight", "am", "pm", "morning", "evening", "afternoon",
    ];
    cadence.split_whitespace().all(|word| {
        recurring_word(word) || is_number(word) || has_clock(word) || TEMPORAL.contains(&word)
    }) && frequency_words(&format!(" {cadence} "), required)
}

/// A one-off date or a duration of the activity is not a cadence.
pub(super) fn frequency(clause: &str, required: &BTreeSet<String>) -> bool {
    if !clause.contains(['(', ')']) {
        return frequency_words(clause, required);
    }
    let mut cleaned = String::new();
    let mut group = String::new();
    let mut adjunct = false;
    let mut depth = 0;
    for c in clause.chars() {
        match c {
            '(' => {
                if depth == 0 {
                    cleaned.push(' ');
                } else {
                    group.push(' ');
                }
                depth += 1;
            }
            ')' => {
                if depth == 0 {
                    return false;
                }
                depth -= 1;
                if depth == 0 {
                    adjunct |= cadence_adjunct(&group, required);
                    cleaned.push(' ');
                    group.clear();
                } else {
                    group.push(' ');
                }
            }
            _ if depth > 0 => group.push(c),
            _ => cleaned.push(c),
        }
    }
    depth == 0 && (adjunct || frequency_words(&cleaned, required))
}

fn frequency_words(clause: &str, required: &BTreeSet<String>) -> bool {
    let recurrent = clause.split_whitespace().any(recurring_word);
    if recurrent {
        return true;
    }
    let periodic = [" every ", " each ", " interval ", " intervals "]
        .iter()
        .any(|cue| clause.contains(cue));
    if periodic {
        return has_number_or_time(clause, required, true)
            || clause.split_whitespace().any(|w| {
                matches!(
                    w.trim_end_matches('.'),
                    "hour" | "day" | "night" | "week" | "month" | "year"
                )
            });
    }
    let mut words = clause.split_whitespace().peekable();
    while let Some(w) = words.next() {
        if matches!(w, "once" | "twice" | "times")
            && matches!(words.next(), Some("a" | "an" | "per"))
            && words.next().is_some_and(|unit| {
                matches!(
                    unit.trim_end_matches('.'),
                    "hour" | "day" | "night" | "week" | "month" | "year"
                )
            })
        {
            return true;
        }
    }
    false
}

/// For a passive "why was X delayed?", an active causal statement can
/// identify a reason before the predicate. Do not accept the same passive
/// sentence with merely an extra time or place.
pub(super) fn cause(clause: &str, required: &BTreeSet<String>) -> bool {
    // A bare "to" may be a destination. Recognize only unambiguous
    // purpose markers introducing a goal after the requested event.
    if [
        " in order to ",
        " so that ",
        " to avoid ",
        " to prevent ",
        " to reduce ",
        " to protect ",
    ]
    .iter()
    .any(|cue| {
        clause.split_once(cue).is_some_and(|(event, purpose)| {
            required.is_subset(&keywords(event)) && !keywords(purpose).is_subset(required)
        })
    }) {
        return true;
    }
    if let Some((_, purpose)) = [" pour ", " por ", " for "]
        .iter()
        .find_map(|p| clause.split_once(p))
    {
        return !keywords(purpose).is_subset(required)
            && !has_number_or_time(purpose, required, true);
    }
    for verb in [
        "delayed",
        "blocked",
        "prevented",
        "damaged",
        "disrupted",
        "stopped",
        "interrupted",
    ] {
        if !required.contains(lemma(verb)) {
            continue;
        }
        if let Some((cause, effect)) = clause.split_once(&format!(" {verb} ")) {
            let actor = keywords(cause);
            if !actor.is_empty()
                && actor.is_disjoint(required)
                && !keywords(effect).is_disjoint(required)
                && !has_number_or_time(cause, required, true)
            {
                return true;
            }
        }
    }
    false
}

/// Check a named monetary field at its assignment. The amount parser
/// independently checks for a number and unit, or an explicit waiver.
/// "The fee includes a deposit of..." describes the deposit, not the fee.
pub(super) fn priced(clause: &str, required: &BTreeSet<String>) -> bool {
    if [
        " below ",
        " above ",
        " cheaper ",
        " less than ",
        " more than ",
        " higher than ",
        " lower than ",
    ]
    .iter()
    .any(|cue| clause.contains(cue))
    {
        return false;
    }
    let mut previous = "";
    let mut field = false;
    let mut qualified = false;
    for token in clause.split_whitespace() {
        let word = token.trim_end_matches(['.', ',', ';', '!']);
        let key = lemma(word);
        if matches!(word, "free" | "waived" | "zero")
            && !matches!(
                previous,
                "is" | "are" | "was" | "were" | "be" | "cost" | "costs"
            )
            && !previous.ends_with(':')
        {
            return false;
        }
        if field {
            if matches!(word, "is" | "are" | "was" | "were" | "of" | "=")
                || word.starts_with(['$', '£', '€', '¥', '₹'])
            {
                field = false;
            } else if matches!(word, "for" | "in" | "under" | "at" | "on" | "per" | "from") {
                qualified = true;
            } else if !qualified
                || matches!(
                    word,
                    "includes" | "applies" | "covers" | "requires" | "plus"
                )
            {
                // A qualifier omitted from the question still belongs
                // to the claim. Keep all such claims for conflict checks.
                return false;
            }
        } else if matches!(
            key,
            "fee" | "deposit" | "price" | "fare" | "allowance" | "fine" | "salary" | "tax"
        ) && required.contains(key)
        {
            field = true;
        }
        if matches!(previous, "is" | "are" | "was" | "were")
            && matches!(word, "included" | "part" | "reviewed" | "paid" | "based")
        {
            return false;
        }
        previous = word;
    }
    true
}

/// A label can govern an explicit period ("notice period is ...") or
/// a duration can modify the subject directly ("six-month contract").
pub(super) fn period(clause: &str, required: &BTreeSet<String>) -> bool {
    // A review interval or an extension is not the length of a loan.
    if required.contains("loan") && required.contains("period") {
        return clause
            .split_whitespace()
            .zip(clause.split_whitespace().skip(1))
            .any(|(cue, value)| {
                (matches!(cue, "is" | "was" | "of" | "lasts" | "to") || cue.ends_with(':'))
                    && is_number(value.split('-').next().unwrap_or(value))
            });
    }
    let mut words = clause.split_whitespace().peekable();
    while let Some(word) = words.next() {
        if word.contains('-')
            && words
                .peek()
                .is_some_and(|next| required.contains(lemma(next.trim_end_matches('.'))))
        {
            return true;
        }
        if (matches!(word, "period" | "duration" | "interval") || required.contains(lemma(word)))
            && (word.ends_with(':')
                || words.peek().is_some_and(|next| {
                    matches!(
                        *next,
                        "is" | "was"
                            | "of"
                            | "with"
                            | "lasts"
                            | "runs"
                            | "for"
                            | "must"
                            | "shall"
                            | "will"
                    )
                }))
        {
            return true;
        }
    }
    false
}

pub(super) fn assertion(clause: &str, reason: bool) -> bool {
    let mut words = clause.split_whitespace().peekable();
    if matches!(
        words.peek(),
        Some(
            &"check"
                | &"see"
                | &"confirm"
                | &"verify"
                | &"ask"
                | &"consult"
                | &"review"
                | &"please"
        )
    ) {
        return false;
    }
    while let Some(word) = words.next() {
        let Some(next) = words.peek().copied() else {
            continue;
        };
        // An event used as a modifier ("opening ceremony") is not a
        // claim about the event itself.
        if matches!(word, "opening" | "closing" | "expiry" | "expiration")
            && !(reason && next == "of")
            && !matches!(
                next,
                "date" | "time" | "is" | "at" | "on" | "in" | "will" | "hours"
            )
        {
            return false;
        }
        if matches!(word, "before" | "after" | "while" | "once")
            && matches!(next, "i" | "you" | "we" | "they" | "he" | "she")
        {
            return false;
        }
    }
    !clause.ends_with(" ago.") && !clause.contains(" listed ") && !clause.contains(" on page ")
}

pub(super) fn repetitions(clause: &str) -> bool {
    let mut words = clause.split_whitespace().peekable();
    while let Some(word) = words.next() {
        if matches!(word.trim_end_matches('.'), "once" | "twice" | "thrice")
            || is_number(word)
                && words
                    .peek()
                    .is_some_and(|unit| matches!(unit.trim_end_matches('.'), "time" | "times"))
        {
            return true;
        }
    }
    false
}

/// Bind a rate to its denominator, so a price "per group of adults" does
/// not become a price per adult merely because both nouns are present.
pub(super) fn rate_units(text: &str) -> BTreeSet<String> {
    let mut units = BTreeSet::new();
    let mut words = text.split_whitespace().peekable();
    while let Some(word) = words.next() {
        match word {
            "per" | "each" | "every" => {}
            "for" if words.peek() == Some(&"one") => {
                words.next();
            }
            _ => continue,
        }
        if let Some(noun) = words.next() {
            units.insert(lemma(noun.trim_end_matches(['.', ',', ';', '!'])).to_owned());
        }
    }
    units
}

pub(super) fn rate_supported(text: &str, units: &BTreeSet<String>) -> bool {
    if units.is_empty() {
        return true;
    }
    let stated = rate_units(text);
    units.iter().all(|unit| {
        stated.contains(unit)
            || text.split_whitespace().any(|word| {
                matches!(
                    (unit.as_str(), word.trim_end_matches('.')),
                    ("day", "daily") | ("month", "monthly") | ("year", "annual")
                )
            })
    })
}

/// An acceptance window supplies a cutoff, but expiry of a discount or
/// storage of an already placed order does not. Check the boundary itself.
pub(super) fn cutoff(sentence: &str) -> bool {
    let lower = sentence.to_lowercase();
    let Some((claim, end)) = lower.split_once(" until ") else {
        return false;
    };
    let Some(boundary) = end.split_whitespace().next() else {
        return false;
    };
    if !has_number_or_time(&format!("until {boundary}"), &BTreeSet::new(), true) {
        return false;
    }
    [" accepts ", " accept ", " takes ", " take "]
        .iter()
        .any(|verb| {
            claim.split_once(verb).is_some_and(|(_, item)| {
                !item.contains(" with ")
                    && !item.contains(" at ")
                    && !item.contains(" by ")
                    && item.split_whitespace().any(|w| {
                        matches!(
                            lemma(w),
                            "order"
                                | "booking"
                                | "reservation"
                                | "apply"
                                | "submit"
                                | "entry"
                                | "request"
                        )
                    })
            })
        })
}

/// A per-slot duration is the length of the interval itself. A wait for
/// a reservation, an advance notice period, or the length of the day is not.
pub(super) fn booking_interval(sentence: &str) -> bool {
    let lower = sentence.to_lowercase();
    let Some((_, span)) = lower.trim_end_matches(['.', '!', ';']).rsplit_once(" in ") else {
        return false;
    };
    let Some((value, unit)) = span.rsplit_once(' ') else {
        return false;
    };
    matches!(
        lemma(unit),
        "block" | "interval" | "slot" | "session" | "increment"
    ) && value.split([' ', '-']).count() == 2
        && has_number_or_time(value, &BTreeSet::new(), false)
}

pub(super) fn direction(clause: &str) -> bool {
    clause.to_lowercase().split_whitespace().any(|word| {
        matches!(
            word.trim_end_matches(['.', '!', ',']),
            "clockwise"
                | "counterclockwise"
                | "anticlockwise"
                | "counter-clockwise"
                | "anti-clockwise"
        )
    })
}

pub(super) fn pricing_unit(clause: &str) -> bool {
    [" per ", " by the ", " for each "].iter().any(|prep| {
        clause.split_once(prep).is_some_and(|(transaction, rest)| {
            let words = keywords(transaction);
            (words.contains("price") || words.contains("charge") || words.contains("bill"))
                && rest.split_whitespace().next().is_some_and(|unit| {
                    matches!(
                        lemma(unit.trim_end_matches(['.', '!', ','])),
                        "metre"
                            | "meter"
                            | "yard"
                            | "foot"
                            | "inch"
                            | "mile"
                            | "kilometre"
                            | "kilometer"
                            | "gram"
                            | "kilogram"
                            | "kilo"
                            | "pound"
                            | "litre"
                            | "liter"
                            | "minute"
                            | "hour"
                            | "day"
                            | "week"
                            | "month"
                            | "year"
                            | "item"
                            | "person"
                            | "unit"
                            | "piece"
                    )
                })
        })
    })
}

pub(super) fn contents(clause: &str, required: &BTreeSet<String>) -> bool {
    [" includes ", " include ", " comes with ", " come with "]
        .iter()
        .any(|verb| {
            clause.split_once(verb).is_some_and(|(subject, items)| {
                let scope = keywords(subject);
                required.iter().all(|w| {
                    w == "include"
                        || scope.contains(w)
                        || matches!(w.as_str(), "price" | "fee" | "cost" | "charge")
                            && scope
                                .iter()
                                .any(|s| matches!(s.as_str(), "price" | "fee" | "cost" | "charge"))
                }) && !keywords(items).is_subset(required)
            })
        })
}

/// Match the sender before the verb and a communication channel
/// immediately after it. A message sent to the named actor is reversed.
pub(super) fn notification(clause: &str, question: &str) -> bool {
    let Some(body) = question
        .split_once(' ')
        .and_then(|(_, s)| s.split_once(' '))
        .map(|(_, s)| s)
    else {
        return false;
    };
    let Some((actor, _)) = [" let me know ", " notify me ", " inform me "]
        .iter()
        .find_map(|link| body.split_once(link))
    else {
        return false;
    };
    let actor = keywords(actor);
    if actor.is_empty() {
        return false;
    }
    [" sends ", " send ", " notifies you by ", " informs you by "]
        .iter()
        .any(|verb| {
            let Some((sender, message)) = clause.split_once(verb) else {
                return false;
            };
            if !actor.is_subset(&keywords(sender)) {
                return false;
            }
            let message = message.strip_prefix("you ").unwrap_or(message);
            let mut words = message
                .strip_prefix("a ")
                .or_else(|| message.strip_prefix("an "))
                .unwrap_or(message)
                .split_whitespace();
            let Some(medium) = words.next() else {
                return false;
            };
            let communication = if verb.ends_with(" by ") {
                channel(medium)
            } else {
                matches!(
                    medium.trim_end_matches('.'),
                    "sms" | "text" | "e-mail" | "email" | "fax"
                )
            };
            communication
                && words.next().is_none_or(|next| {
                    matches!(next, "when" | "once" | "that" | "after" | "about" | "as")
                })
        })
}
