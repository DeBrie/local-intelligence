//! Conservative literal value recognition. Normalized units are used
//! only for comparing monetary claims, never to rewrite the quote.
use std::collections::BTreeSet;

fn currency(word: &str) -> bool {
    [
        "usd", "gbp", "eur", "dollars", "pence", "cents", "pounds", "euros", "euro", "$", "£", "€",
    ]
    .contains(&word)
}

/// Only a money literal may intervene in "raised <value> for ...".
pub(super) fn is_money(value: &str) -> bool {
    let mut words = value.split_whitespace();
    let Some(first) = words.next() else {
        return false;
    };
    let amount = match words.next() {
        Some(word) if currency(first) => word,
        Some(word) if currency(word) => first,
        None => match first.strip_prefix(['£', '$', '€', '¥', '₹']) {
            Some(amount) => amount,
            None => return false,
        },
        _ => return false,
    };
    words.next().is_none() && (is_number(amount) || amount.parse::<f64>().is_ok_and(f64::is_finite))
}

pub(super) fn amount(text: &str) -> Option<String> {
    let mut before_previous = "";
    let mut previous = "";
    let mut words = text
        .split_whitespace()
        .map(|token| token.trim_matches(['.', ',', ';', '!']))
        .peekable();
    while let Some(word) = words.next() {
        if matches!(word, "waived" | "free" | "zero" | "none") {
            return Some("zero".into());
        }
        let amount = word.trim_matches(['£', '$', '€', '¥', '₹', '%']);
        let next = words.peek().copied().unwrap_or_default();
        if !word.starts_with(|c: char| c.is_ascii_digit()) && is_number(word) && currency(next) {
            return Some(format!("{word} {next}"));
        }
        // Bare numbers only qualify in a direct statement such as "fee: 125".
        let direct = next.is_empty()
            && (previous.ends_with(':') || matches!(previous, "is" | "are" | "was" | "of"));
        if amount.starts_with(|c: char| c.is_ascii_digit())
            && amount
                .chars()
                .all(|c| c.is_ascii_digit() || matches!(c, ',' | '.'))
            && (amount != word || direct || currency(previous) || currency(next))
        {
            // A price in an unrelated modifier such as "a £20 voucher"
            // cannot supply a fee. Look for a value assignment, money
            // predicate or labelled field directly introducing it.
            let cue = if currency(previous) {
                before_previous
            } else {
                previous
            };
            // "Raised $50 for X" describes proceeds. "Raised prices by
            // $50" and "raised $50 fees" do not state the amount raised.
            let proceeds = cue == "raised"
                && !word.ends_with('%')
                && (next == "for" || currency(next) && words.clone().nth(1) == Some("for"));
            if !(cue.ends_with(':') || PRICE_CUES.contains(&cue) || proceeds) {
                before_previous = previous;
                previous = word;
                continue;
            }
            let unit = if currency(previous) {
                previous
            } else if currency(next) {
                next
            } else {
                word.trim_matches(|c: char| c.is_ascii_digit() || matches!(c, ',' | '.'))
            };
            let unit = match unit {
                "usd" | "dollars" => "$",
                "gbp" | "pounds" => "£",
                "eur" | "euros" | "euro" => "€",
                other => other,
            };
            return Some(format!("{unit}{amount}"));
        }
        before_previous = previous;
        previous = word;
    }
    None
}

pub(super) fn has_number_or_time(text: &str, required: &BTreeSet<String>, when: bool) -> bool {
    let mut previous = "";
    let mut words = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .peekable();
    while let Some(word) = words.next() {
        let next = words.peek().copied().unwrap_or_default();
        // A room or section number is not a date or a duration.
        let identifier = [
            "exit", "page", "section", "room", "platform", "gate", "chapter", "plan", "floor",
            "table", "figure",
        ]
        .contains(&previous);
        let number = is_number(word) && !required.contains(word) && !identifier;
        let unit = matches!(next, "business" | "working" | "calendar")
            && words.clone().nth(1).is_some_and(|u| {
                matches!(u, "day" | "days" | "week" | "weeks" | "hours")
                    || next == "calendar" && matches!(u, "month" | "months" | "year" | "years")
            })
            || matches!(next, "mois" | "mes" | "meses")
            || DURATION_UNITS.contains(&next.strip_suffix('s').unwrap_or(next));
        if number && unit || word == "a" && next == "fortnight" {
            return true;
        }
        if when {
            if matches!(word, "start" | "beginning" | "end")
                && next == "of"
                && matches!(words.clone().nth(1), Some("each" | "every"))
            {
                return true;
            }
            // Recurring weekday names have plural inflections, but
            // arbitrary words with trailing s are not calendar values.
            let day = word
                .strip_suffix('s')
                .filter(|base| base.ends_with("day") && CALENDAR.contains(base))
                .unwrap_or(word);
            // A weekday in "with Saturday tickets" qualifies an
            // object and does not establish when the event occurs.
            let modifier = day.ends_with("day")
                && matches!(previous, "with" | "a" | "an" | "the" | "its" | "our")
                && !next.is_empty()
                && !matches!(next, "morning" | "afternoon" | "evening" | "night");
            let calendar = !modifier && CALENDAR.contains(&day);
            // "may expire" and "I am" are not timestamps.
            let date_context = matches!(
                previous,
                "in" | "on" | "by" | "until" | "from" | "before" | "after"
            ) || is_number(previous)
                || is_number(next);
            if (calendar && !required.contains(day))
                || (date_context
                    && (word == "may" || matches!(word.parse::<u16>(), Ok(1000..=2999))))
                || (number && matches!(next, "am" | "pm"))
            {
                return true;
            }
        }
        previous = word;
    }
    when && has_clock(text)
}

pub(super) fn has_clock(text: &str) -> bool {
    let mut prior = "";
    text.split_whitespace().any(|token| {
        let token = token.trim_end_matches(['.', ',', ';', '!']);
        let by_hour = matches!(prior, "at" | "until" | "las" | "às" | "alle" | "à" | "um")
            && is_number(token)
            && (!token.as_bytes()[0].is_ascii_digit() || matches!(token.parse::<u8>(), Ok(0..=23)));
        let previous = prior;
        prior = token;
        let clock = token
            .strip_suffix("am")
            .or_else(|| token.strip_suffix("pm"))
            .unwrap_or(token);
        if let Some((hour, minute)) = clock.split_once(':') {
            return hour.len() <= 2
                && matches!(hour.parse::<u8>(), Ok(0..=23))
                && minute.len() == 2
                && matches!(minute.parse::<u8>(), Ok(0..=59));
        }
        by_hour
            || matches!(token, "hours" | "heure" | "heures" | "uhr" | "horas")
                && is_number(previous)
            || matches!(token, "midnight" | "noon" | "midi" | "minuit")
            || clock != token && matches!(clock.parse::<u8>(), Ok(1..=12))
    })
}

// Small cardinals and round numbers in the supported question forms.
// The source spelling remains untouched. Never guess numeric OCR errors.
pub(super) fn is_number(word: &str) -> bool {
    (!word.is_empty() && word.bytes().all(|c| c.is_ascii_digit())) || CARDINALS.contains(&word)
}

// Keep vocabulary grouped by language and semantic function.

#[rustfmt::skip]
const PRICE_CUES: &[&str] = &[
    "is", "are", "was", "were", "of", "at", "to", "=",
    "pay", "paid", "pays", "owe", "owes", "owed", "cost", "costs", "charge", "charged", "charges",
    "price", "fee", "deposit", "budget", "approved", "allocated", "aside",
    "coûte", "coûtent", "cuesta", "cuestan", "costa", "kostet", "de", "beträgt",
];

#[rustfmt::skip]
const DURATION_UNITS: &[&str] = &[
    "second", "minute", "fortnight", "minuto", "segundo", "hour", "day", "week", "month", "year",
    "heure", "jour", "semaine", "an",
    "hora", "día", "dia", "semana", "mese", "año",
    "uhr", "stunde", "stunden", "tag", "tage", "tagen", "woche", "wochen", "monat", "monate",
    "jahr", "jahre",
    "ore", "giorno", "giorni", "settimane", "mesi", "anni",
];

#[rustfmt::skip]
const CALENDAR: &[&str] = &[
    "morning", "afternoon", "evening", "dawn", "dusk", "sunrise", "sunset",
    "lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "sábados", "domingo",
    "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche",
    "montag", "dienstag", "mittwoch", "donnerstag", "freitag", "samstag", "sonntag",
    "lunedì", "martedì", "mercoledì", "giovedì", "venerdì", "sabato", "domenica",
    "maandag", "dinsdag", "woensdag", "donderdag", "vrijdag", "zaterdag", "zondag",
    "zonsopgang", "zonsondergang", "middaguur", "middernacht",
    "monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday",
    "weekend", "weekends", "weekday", "weekdays",
    "noon", "midnight", "today", "tomorrow", "yesterday", "daily", "weekly", "monthly",
    "annually",
    "january", "february", "march", "april", "june", "july", "august", "september", "october",
    "november", "december",
    "enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre",
    "octubre", "noviembre", "diciembre",
    "janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre",
    "octobre", "novembre", "décembre",
    "januar", "februar", "märz", "juni", "juli", "oktober", "dezember",
    "gennaio", "febbraio", "aprile", "maggio", "giugno", "luglio", "settembre", "ottobre", "dicembre",
    "janeiro", "fevereiro", "março", "maio", "junho", "julho", "setembro", "outubro", "novembro", "dezembro",
];

#[rustfmt::skip]
const CARDINALS: &[&str] = &[
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen",
    "nineteen",
    "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety", "hundred",
    "thousand", "million",
    "deux", "trois", "quatre", "cinq", "sept", "huit", "neuf", "dix", "onze", "douze", "treize",
    "quatorze", "quinze", "seize", "dix-sept", "dix-huit", "dix-neuf",
    "vingt", "trente", "quarante", "cinquante", "soixante",
    "dos", "tres", "cuatro", "cinco", "seis", "siete", "ocho", "nueve", "diez", "once", "doce",
    "trece", "catorce", "quince", "dieciséis", "diecisiete", "dieciocho", "diecinueve", "veinte",
    "treinta", "cuarenta", "cincuenta", "sesenta", "setenta", "ochenta", "noventa", "cien",
    "zwei", "drei", "vier", "fünf", "sechs", "sieben", "acht", "neun", "zehn",
    "dois", "duas", "três", "quatro", "seis", "sete", "oito", "nove", "dez",
];

/// Bind the payer and money to a return. "Gives a £5 voucher" and a
/// fee charged to the named payer must not count as a cash refund.
pub(super) fn refund(clause: &str, required: &BTreeSet<String>) -> bool {
    let Some((payer, tail)) = [" refunds ", " refund ", " gives ", " give "]
        .into_iter()
        .find_map(|v| clause.split_once(v))
    else {
        return false;
    };
    let payer = super::lexicon::keywords(payer);
    if payer.is_empty() || !payer.is_subset(required) {
        return false;
    }
    let Some((payment, item)) = tail.split_once(" for ") else {
        return false;
    };
    // A modifier on the payer or recipient cannot stand in for the
    // returned item. Its own terms must be present after "for".
    let subject = super::lexicon::keywords(item);
    if !required
        .difference(&payer)
        .all(|key| matches!(key.as_str(), "give" | "back" | "refund") || subject.contains(key))
    {
        return false;
    }
    let payment = payment.strip_suffix(" back").unwrap_or(payment);
    let money = is_money(payment)
        || payment.split_once(' ').is_some_and(|(recipient, value)| {
            recipient.chars().all(char::is_alphabetic)
                && !matches!(
                    recipient,
                    "a" | "the" | "an" | "under" | "over" | "about" | "only"
                )
                && is_money(value)
        });
    money
        && (clause.contains(" refund")
            || clause.contains(" back for ")
            || item.trim_end_matches(['.', '!', ';']).ends_with(" back"))
}
