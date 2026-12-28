//! Normalized keys are for matching only. Never use them for the displayed
//! answer, for parsing values or for transforming the stored text.
use crate::rag::terms;
use std::collections::BTreeSet;
use unicode_normalization::UnicodeNormalization;

pub(super) fn singular(word: &str) -> &str {
    if word.len() > 3
        && word
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c == b'0' || c == b'1')
        && !word.ends_with("ss")
    {
        if word.ends_with("sses") || word.ends_with("xes") || word.ends_with("shes") {
            &word[..word.len() - 2]
        } else {
            word.strip_suffix('s').unwrap_or(word)
        }
    } else {
        word
    }
}

pub(super) fn lemma(word: &str) -> &str {
    // Restrict stemming to common inflections. "expiration" and "expiring"
    // describe the same event. Short nouns and arbitrary IDs are left alone.
    match word {
        "open" | "opens" | "opening" | "opened" => "open",
        "close" | "closes" | "closing" | "closed" => "close",
        "expire" | "expired" | "expiring" | "expiration" | "expiry" => "expire",
        "delivered" | "deliveries" => "delivery",
        "departures" | "departure" | "departed" => "depart",
        "reaches" | "reached" | "reaching" => "reach",
        "billed" | "billing" => "billing",
        "canceled" | "cancelled" | "cancelling" | "canceling" => "cancel",
        "discovered" | "discovering" | "discovers" => "discover",
        "fired" | "firing" => "fire",
        "assigned" | "assigning" => "assign",
        "accepted" | "accepting" => "accept",
        "issued" | "issuing" => "issue",
        "submitted" | "submitting" | "submission" | "submissions" => "submit",
        "travelling" | "traveling" | "traveled" | "travelled" => "travel",
        "finished" | "finishes" | "finishing" => "finish",
        "began" | "beginning" | "starting" => "start",
        "ending" | "ended" => "end",
        "arrivals" | "arrival" | "arrived" => "arrive",
        "ordered" | "ordering" => "order",
        "selling" | "sold" => "sell",
        "cutoff" => "deadline",
        "refunded" | "refunding" => "refund",
        "borrowed" | "borrowing" => "borrow",
        "lent" | "lending" => "lend",
        "reserved" | "reserving" => "reserve",
        "booked" => "book",
        "packed" | "packing" => "pack",
        "fed" | "feeding" => "feed",
        "emptied" | "emptying" => "empty",
        "washed" | "washing" => "wash",
        "changed" | "changing" => "change",
        "sent" | "sending" => "send",
        "provided" | "providing" => "provide",
        "checked" | "checking" => "check",
        "assessed" | "assessing" => "assess",
        "reviewed" | "reviewing" => "review",
        "took" | "taking" | "taken" => "take",
        "brought" | "bringing" => "bring",
        "carried" | "carrying" => "carry",
        "dropped" | "dropping" => "drop",
        "restarting" | "restarted" => "restart",
        "showed" | "shown" | "showing" => "show",
        "requested" | "requesting" => "request",
        "collected" | "collecting" => "collect",
        "distributed" | "distributing" | "distribution" => "distribute",
        "practises" | "practise" | "practising" | "practicing" => "practice",
        "rehearsed" | "rehearsing" | "rehearsals" | "rehearsal" => "rehearse",
        "repaired" | "repairing" => "repair",
        "marked" | "marking" => "mark",
        "performed" | "performing" => "perform",
        "moved" | "moving" | "relocate" | "relocated" | "relocates" | "relocating" => "move",
        "purchased" | "buying" | "purchasing" | "bought" => "purchase",
        "exchanged" | "exchanging" | "swapped" | "swapping" | "swap" | "swaps" => "exchange",
        "dripping" | "dripped" => "drip",
        "connecting" | "connection" => "connect",
        "priced" | "pricing" => "price",
        "used" | "using" => "use",
        "raised" | "raising" => "raise",
        "stored" | "storing" => "store",
        "tested" | "testing" => "test",
        "kept" | "keeping" => "keep",
        "reported" | "reporting" => "report",
        "payment" | "payments" | "paying" | "paid" => "pay",
        "insured" | "insuring" => "insure",
        "inspections" | "inspection" | "inspected" => "inspect",
        "returning" | "returned" => "return",
        "charged" | "charging" => "charge",
        "required" | "requires" | "requirement" | "requirements" => "require",
        "covered" | "covering" | "coverage" => "cover",
        "allowed" | "allows" | "permitted" | "permits" | "permit" => "allow",
        "begins" | "begin" | "starts" | "started" => "start",
        "colour" => "color",
        "renewing" | "renewed" | "renewal" | "renewals" => "renew",
        "applied" | "applying" | "applications" | "application" => "apply",
        "written" | "writing" => "write",
        "largest" | "highest" => "maximum",
        "smallest" | "lowest" => "minimum",
        "faut" | "doivent" | "devoir" => "doit",
        "envoyé" | "envoyée" | "envoie" => "envoyer",
        "alquilar" | "alquilan" => "alquiler",
        "requiere" | "requieren" | "necesitan" => "necesita",
        "prestada" | "prestado" | "prestados" | "prestadas" => "presta",
        // Common irregular forms and nominal equivalents. Predicates are
        // retained as keys, rather than accepting any verb in context.
        "chose" | "chosen" | "chooses" | "choosing" | "select" | "selects" | "selected" => "choose",
        "approve" | "approved" | "approving" | "approval" => "approve",
        "accepts" | "acceptance" => "accept",
        "indicate" | "indicates" | "indicated" | "means" | "meaning" | "signifies" => "mean",
        "flash" | "flashes" | "flashing" | "blinking" | "blinks" => "blink",
        "rent" | "rental" | "rented" | "renting" | "hired" | "hiring" => "hire",
        "train" | "trains" | "railway" => "rail",
        "bike" | "bikes" | "bicycles" => "bicycle",
        "allocates" | "allocated" | "allocation" | "budgeted" => "budget",
        "each" | "every" => "per",
        "tarif" | "tarifs" | "prix" | "coûte" | "coûtent" => "coût",
        "préstamo" | "préstamos" | "prestan" => "presta",
        "accueillir" | "accueillent" => "accueille",
        "centre" => "center",
        "precios" | "cuesta" | "cuestan" => "precio",
        "acceder" | "accede" | "acceden" => "acceso",
        "aforo" | "caben" | "caber" => "capacidad",
        "partent" | "partira" | "partiront" => "départ",
        "comienza" | "comienzan" | "empiezan" => "empieza",
        _ => singular(word),
    }
}

pub(super) fn keywords(text: &str) -> BTreeSet<String> {
    let text = text.nfc().collect::<String>().to_lowercase();
    let normalized = text.replace("-\r\n", "").replace("-\n", "");
    // Resolve multiword relations before the index drops short prepositions.
    let mut normalized = format!(" {normalized} ");
    for (phrase, relation) in [
        (" pick up ", " collect "),
        (" picks up ", " collect "),
        (" picked up ", " collect "),
        (" picking up ", " collect "),
        (" hand out ", " distribute "),
        (" hands out ", " distribute "),
        (" handed out ", " distribute "),
        (" give out ", " distribute "),
        (" gives out ", " distribute "),
        (" gave out ", " distribute "),
        (" sign off on ", " approve "),
        (" signs off on ", " approve "),
        (" signed off on ", " approve "),
        (" checks over ", " inspect "),
        (" checked over ", " inspect "),
        (" drop off ", " dropoff "),
        (" due back ", " due return "),
        (" for the whole ", " throughout "),
        (" in writing ", " written "),
        (" shuts down ", " shutdown "),
        (" shut down ", " shutdown "),
        (" shutting down ", " shutdown "),
        (" sets up ", " setup "),
        (" set up ", " setup "),
        (" comes with ", " include "),
        (" come with ", " include "),
        (" included in ", " include "),
        (" included with ", " include "),
        (" leave from ", " depart from "),
        (" leaves from ", " depart from "),
        (" set aside ", " budget "),
        (" sets aside ", " budget "),
        (" up to ", " maximum "),
        (" at most ", " maximum "),
        (" not more than ", " maximum "),
        (" at least ", " minimum "),
    ] {
        if normalized.contains(phrase) {
            normalized = normalized.replace(phrase, relation);
        }
    }
    let mut keys: BTreeSet<_> = terms(&normalized)
        .into_keys()
        .filter(|s| {
            !matches!(
                s.as_str(),
                "did" | "its" | "much" | "many" | "please" | "was" | "were"
            )
        })
        .map(|s| {
            if s.len() > 4 && s.ends_with("ies") && !matches!(s.as_str(), "series" | "species") {
                format!("{}y", &s[..s.len() - 3])
            } else {
                lemma(&s).to_owned()
            }
        })
        .collect();
    // "A" may name a schedule or tier even though the ordinary lexical
    // tokenizer discards the article. Bind it to the preceding label.
    let lower = normalized;
    let mut previous = "";
    for word in lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
    {
        if word.len() == 1
            && word.as_bytes()[0].is_ascii_alphabetic()
            && [
                "schedule", "annex", "appendix", "exhibit", "clause", "section", "area", "room",
                "zone", "tier", "plan", "option", "class", "group", "route", "version", "type",
                "line", "gate", "unit", "building", "site", "table",
            ]
            .contains(&previous)
        {
            keys.insert(format!("{previous}:{word}"));
        }
        previous = word;
    }
    // Preserve the distinction between an instrument ("marked X with Y")
    // and the marked object itself. This key is local to colour questions.
    if lower
        .split_once(" marked ")
        .is_some_and(|(_, rest)| rest.contains(" with "))
    {
        keys.insert("#instrument".into());
    }
    if let Some((_, rest)) = lower.split_once(" raised ") {
        if let Some((value, _)) = rest.split_once(" for ") {
            if super::values::is_money(value) {
                keys.insert("#proceeds".into());
            }
        }
    }
    constructions(&lower, &mut keys);
    keys
}

/// Bind arguments which a plain bag of words would interchange. These
/// keys verify a clause locally and are not persisted as index terms.
fn noun(phrase: &str) -> &str {
    let phrase = phrase.trim();
    phrase.strip_prefix("the ").unwrap_or(phrase)
}

pub(super) fn transition(subject: &str, state: &str) -> String {
    format!("#until:{}:{state}", noun(subject))
}

pub(super) fn retention(actor: &str) -> String {
    format!("#keeps:{}", noun(actor))
}

pub(super) fn loan(lender: &str, item: &str, borrower: &str) -> String {
    format!("#loan:{}:{}:{}", noun(lender), noun(item), noun(borrower))
}

fn constructions(text: &str, keys: &mut BTreeSet<String>) {
    let text = text.trim_end_matches([' ', '.', ',', '!', ';']);
    if [
        " must submit ",
        " required to submit ",
        " must file ",
        " have to file ",
        " has to file ",
    ]
    .iter()
    .any(|p| text.contains(p))
    {
        keys.insert("#must-submit".into());
    }
    for verb in [" keeps ", " keep ", " hold ", " holds "] {
        if let Some((actor, rest)) = text.split_once(verb) {
            if actor.len() < 150 && rest.contains(" for ") {
                keys.insert(retention(actor.strip_suffix(" will").unwrap_or(actor)));
            }
        }
    }
    // "By Thursday" is a deadline. Require an actual delivery medium
    // immediately following the delivery or arrival predicate.
    for verb in [" delivered ", " arrives ", " arrive ", " sent "] {
        if let Some((_, rest)) = text.split_once(verb) {
            if let Some(method) = rest
                .strip_prefix("by ")
                .or_else(|| rest.strip_prefix("via "))
            {
                let method = method
                    .strip_prefix("registered ")
                    .or_else(|| method.strip_prefix("recorded "))
                    .unwrap_or(method);
                if method
                    .split_whitespace()
                    .next()
                    .is_some_and(super::guard::channel)
                {
                    keys.insert("#delivery-method".into());
                }
            }
        }
    }
    if text
        .split_once(" performs ")
        .or_else(|| text.split_once(" perform "))
        .is_some_and(|(_, rest)| {
            rest.starts_with("in ") || rest.starts_with("at ") || rest.starts_with("on ")
        })
    {
        keys.insert("#performance".into());
    }
    if let Some((lender, rest)) = text
        .split_once(" lends ")
        .or_else(|| text.split_once(" lend "))
    {
        if let Some((item, tail)) = rest.split_once(" to ") {
            if let Some((borrower, period)) = tail.split_once(" for ") {
                if lender.len() + item.len() + borrower.len() < 200
                    && period
                        .split_whitespace()
                        .next()
                        .is_some_and(super::is_number)
                {
                    keys.insert(loan(lender, item, borrower));
                }
            }
        }
    }
    // Direct loans may also name the institution through membership.
    // Preserve the eligibility condition in the quote, and never apply
    // such terms to a named borrower or another organisation.
    if let Some((actor, rest)) = text
        .trim()
        .split_once(" can borrow ")
        .or_else(|| text.trim().split_once(" may borrow "))
    {
        if let Some((item, period)) = rest.split_once(" for ") {
            if let Some(lender) = actor.strip_prefix("members of ") {
                let period = period.strip_prefix("up to ").unwrap_or(period);
                if lender.len() + item.len() < 200
                    && period.split_whitespace().count() <= 3
                    && super::has_number_or_time(period, &BTreeSet::new(), false)
                {
                    keys.insert(loan(lender, item, "i"));
                }
            }
        }
    }
    if let Some((borrower, rest)) = text.split_once(" can keep ") {
        if let Some((item, tail)) = rest.split_once(" from ") {
            if let Some((lender, period)) = tail.split_once(" for ") {
                if lender.len() + item.len() + borrower.len() < 200
                    && period
                        .split_whitespace()
                        .next()
                        .is_some_and(super::is_number)
                {
                    keys.insert(loan(lender, item, borrower));
                }
            }
        }
    }
    // "Takes N hours to cool" describes cooling time. A separate
    // duration elsewhere in a sentence naming cooling cannot qualify.
    if let Some((subject, rest)) = text
        .split_once(" takes ")
        .or_else(|| text.split_once(" take "))
        .or_else(|| text.split_once(" needs "))
        .or_else(|| text.split_once(" need "))
    {
        if let Some((period, end)) = rest.split_once(" to ") {
            if period.split_whitespace().count() <= 3
                && super::has_number_or_time(period, &BTreeSet::new(), false)
            {
                let state = end.strip_prefix("be ").unwrap_or(end);
                let state = state.split_once(" before ").map_or(state, |(verb, _)| verb);
                if subject.len() < 150 && state.len() < 40 && state.chars().all(char::is_alphabetic)
                {
                    keys.insert(transition(subject, state));
                }
            }
        }
    }
    if let Some((passengers, _)) = text.split_once(" can ride in ") {
        if let Some(noun) = passengers.split_whitespace().next_back() {
            keys.insert(format!("#capacity:{}", lemma(noun)));
        }
    }
    if let Some((_, tail)) = text
        .split_once(" seats ")
        .or_else(|| text.split_once(" seat "))
    {
        let mut words = tail.split_whitespace();
        if words.next().is_some_and(super::is_number) {
            if let Some(noun) = words.next() {
                keys.insert(format!("#capacity:{}", lemma(noun)));
            }
        }
    }
}

fn east_asian(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{ac00}'..='\u{d7af}')
}

/// Candidate selection can use broader keys than answer verification. A
/// matching bigram or OCR-folded word alone cannot authorize a quote.
pub(crate) fn evidence_keys(text: &str) -> BTreeSet<String> {
    let mut result = BTreeSet::new();
    for key in keywords(text) {
        if key.starts_with('#') {
            continue;
        }
        if key.chars().any(east_asian) {
            for (a, b) in key.chars().zip(key.chars().skip(1)) {
                if east_asian(a) && east_asian(b) {
                    result.insert(format!("{a}{b}"));
                }
            }
        } else if key.is_ascii() && key.len() >= 4 {
            // Fold before stemming for confusions like c1osing -> closing.
            let canonical = key.replace('0', "o").replace('1', "l");
            let folded = lemma(&canonical).replace('l', "i");
            result.insert(folded);
        } else {
            result.insert(key);
        }
    }
    result
}

/// Accept one damaged *anchor*, never a guessed value. Require a separate
/// intact anchor. In particular, a near-match on a number or short ID cannot
/// move evidence between two different plans.
pub(super) fn repair_anchor(
    text: &str,
    required: &BTreeSet<String>,
    mut words: BTreeSet<String>,
    question: &str,
) -> BTreeSet<String> {
    let mut missing = required.iter().filter(|term| !words.contains(*term));
    let Some(term) = missing.next() else {
        return words;
    };
    let strong = required
        .intersection(&words)
        .filter(|w| w.len() >= 3 && w.chars().all(char::is_alphabetic))
        .take(2)
        .count();
    if strong == 0 {
        return words;
    }
    if let Some(other) = missing.next() {
        // Two missing tokens may be one word split by the scanner in
        // the question. Their order and adjacency must be attested, and
        // a source token must match the complete joined spelling.
        if strong == 2
            && missing.next().is_none()
            && term.len() >= 2
            && other.len() >= 2
            && (6..=32).contains(&(term.len() + other.len()))
            && term
                .bytes()
                .chain(other.bytes())
                .all(|b| b.is_ascii_lowercase())
        {
            let parts = question.split_whitespace();
            for (left, right) in parts.clone().zip(parts.skip(1)) {
                if (lemma(left) == term && lemma(right) == other)
                    || (lemma(left) == other && lemma(right) == term)
                {
                    if words.remove(lemma(&format!("{left}{right}"))) {
                        words.insert(term.clone());
                        words.insert(other.clone());
                    }
                    break;
                }
            }
        }
        return words;
    }
    if !(4..=32).contains(&term.len()) || !term.bytes().all(|c| c.is_ascii_lowercase()) {
        return words;
    }
    // Permit the attested regular past of a required verb. Do not stem
    // arbitrary long tokens down to a common short prefix.
    let damaged = words.iter().find(|w| {
        if regular_form(w, term) {
            return true;
        }
        // Restore an OCR-confused character before considering an
        // inflection, e.g. -ti0n. Never fold a number or an ID as a value.
        if w.bytes().filter(u8::is_ascii_digit).count() == 1
            && (lemma(&w.replace('0', "o")) == term
                || lemma(&w.replace('1', "i")) == term
                || lemma(&w.replace('1', "l")) == term)
        {
            return true;
        }
        if !w.is_ascii() && term.len() >= 6 {
            // One stray combining accent on an otherwise ASCII term.
            let mut marks = 0;
            let plain = w
                .nfd()
                .filter(|c| {
                    if unicode_normalization::char::is_combining_mark(*c) {
                        marks += 1;
                        return false;
                    }
                    true
                })
                .collect::<String>();
            return marks == 1 && lemma(&plain) == term;
        }
        if w.len() != term.len() || !w.is_ascii() {
            return false;
        }
        let mut diffs = w.bytes().zip(term.bytes()).filter(|(a, b)| a != b);
        let Some((a, b)) = diffs.next() else {
            return false;
        };
        if diffs.next().is_some() {
            return false;
        }
        // Lower confidence glyph pairs require two intact anchors and
        // a longer alphabetic token. Do not fold IDs or numeric values.
        matches!(
            (a, b),
            (b'0', b'o') | (b'1', b'i' | b'l') | (b'l', b'i') | (b'i', b'l')
        ) || strong == 2
            && term.len() >= 6
            && w.starts_with(&term[..1])
            && matches!(
                (a.min(b), a.max(b)),
                (b'c', b'e') | (b'l', b't') | (b'v', b'y')
            )
    });
    if let Some(word) = damaged.cloned() {
        words.remove(&word);
        words.insert(term.clone());
    } else {
        // Some scanners segment a printed m into rn. Require two
        // additional anchors and a long word, never a short name or ID.
        if strong == 2 && term.len() >= 7 {
            let match_word = words.iter().find(|w| {
                w.len().abs_diff(term.len()) == 1
                    && w.is_ascii()
                    && (w.replacen("rn", "m", 1) == *term || term.replacen("rn", "m", 1) == **w)
            });
            if let Some(word) = match_word.cloned() {
                words.remove(&word);
                words.insert(term.clone());
                return words;
            }
        }
        let lower = text.to_lowercase();
        let mut previous = "";
        for word in lower.split_whitespace() {
            let next = word.trim_end_matches(['.', ',', ';', ':', '!']);
            if previous.len() >= 2
                && next.len() >= 2
                && previous.len() + next.len() <= 33
                && lemma(&format!("{previous}{next}")) == term
            {
                words.remove(lemma(previous));
                words.remove(lemma(next));
                words.insert(term.clone());
                break;
            }
            previous = word;
        }
    }
    words
}

/// Only match full, observable inflections of a known anchor. Never
/// truncate arbitrary tokens to an approximate common prefix.
fn regular_form(word: &str, base: &str) -> bool {
    if base.ends_with('e')
        && (word.strip_suffix('d') == Some(base)
            || word.strip_suffix("ing") == base.strip_suffix('e'))
    {
        return true;
    }
    let Some(stem) = word.strip_suffix("ing").or_else(|| word.strip_suffix("ed")) else {
        return false;
    };
    if stem == base {
        return true;
    }
    // Doubled final consonant, e.g. plan/planned, travel/travelling.
    matches!(
        base.as_bytes().last(),
        Some(b'b' | b'd' | b'g' | b'l' | b'm' | b'n' | b'p' | b'r' | b't')
    ) && stem
        .strip_prefix(base)
        .is_some_and(|suffix| suffix.len() == 1 && base.ends_with(suffix))
}
