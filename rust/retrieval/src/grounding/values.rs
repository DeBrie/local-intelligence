//! Conservative literal value recognition. Normalized units are used
//! only for comparing monetary claims, never to rewrite the quote.
use std::collections::BTreeSet;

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
        let currency = |word| {
            [
                "usd", "gbp", "eur", "dollars", "pence", "cents", "pounds", "euros", "euro", "$",
                "£", "€",
            ]
            .contains(&word)
        };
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
            if !(cue.ends_with(':') || PRICE_CUES.contains(&cue)) {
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
            && words
                .clone()
                .nth(1)
                .is_some_and(|u| matches!(u, "day" | "days" | "week" | "weeks" | "hours"))
            || matches!(next, "mois" | "mes" | "meses")
            || DURATION_UNITS.contains(&next.strip_suffix('s').unwrap_or(next));
        if number && unit {
            return true;
        }
        if when {
            if matches!(word, "start" | "beginning" | "end")
                && next == "of"
                && matches!(words.clone().nth(1), Some("each" | "every"))
            {
                return true;
            }
            let calendar = CALENDAR.contains(&word);
            // "may expire" and "I am" are not timestamps.
            let date_context = matches!(
                previous,
                "in" | "on" | "by" | "until" | "from" | "before" | "after"
            ) || is_number(previous)
                || is_number(next);
            if (calendar && !required.contains(word))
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
        let by_hour = matches!(prior, "at" | "las" | "às" | "alle" | "à" | "um")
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
    "second", "minute", "minuto", "segundo", "hour", "day", "week", "month", "year",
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
];
