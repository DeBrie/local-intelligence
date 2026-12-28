//! Syntactic checks independent of retrieval score. A new word in a
//! matching clause is not, by itself, a value for the requested field.
use super::lexicon::{keywords, lemma};
use super::{has_number_or_time, is_number};
use std::collections::BTreeSet;

pub(super) fn unsupported(text: &str) -> bool {
    // A bound is affirmative evidence. Exempt only the operator, so a
    // second negation elsewhere in the sentence still disqualifies it.
    let normalized = text
        .replace("not more than ", "at most ")
        .replace("no more than ", "at most ")
        .replace("no later than ", "by ")
        .replace("no less than ", "at least ");
    let words = normalized
        .split_whitespace()
        .map(|w| w.trim_matches(['.', ',', ';', '!']));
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
    if normalized
        .split_whitespace()
        .zip(normalized.split_whitespace().skip(1))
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

/// A one-off date or a duration of the activity is not a cadence.
pub(super) fn frequency(clause: &str, required: &BTreeSet<String>) -> bool {
    let recurrent = clause.split_whitespace().any(|w| {
        matches!(
            w.trim_matches(['.', '(', ')', ',', ':']),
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
    });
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

pub(super) fn assertion(clause: &str) -> bool {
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
