//! Parse a question once. Preserve the subject and its scope, then
//! enforce any removed interrogative or auxiliary in the answer guards.
use super::{keywords, lemma, Detail, Detail::*};
use std::collections::BTreeSet;

pub(super) fn subject(text: &str) -> (Detail, BTreeSet<String>, String) {
    let (mut kind, subject, head) = interrogative(text);
    // Resolve possessives before building scope labels. "Group's"
    // has one token, while "Group S's" must retain the letter S.
    let subject = if matches!(kind, Time | Clock | Duration | Amount | Place) {
        subject.replace("'s ", " ").replace("’s ", " ")
    } else {
        subject
    };
    // French verb-pronoun inversion is absent in the declarative source.
    let mut required = if subject.contains('-')
        && matches!(
            text.split_whitespace().next(),
            Some("que" | "quand" | "comment" | "pourquoi" | "combien" | "où" | "quel" | "quelle")
        ) {
        let mut declarative = subject;
        for clitic in ["-t-elle", "-t-il", "-elle", "-il", "-on"] {
            declarative = declarative.replace(clitic, "");
        }
        keywords(&declarative)
    } else {
        keywords(&subject)
    };
    if required.len() > 1 {
        for word in ["my", "should", "would", "your"] {
            required.remove(word);
        }
    }
    // Romance-language questions often change determiners or introduce
    // clitics absent from the declarative passage. Retain subject,
    // relation and modifiers; do not discard comparable short English IDs.
    if matches!(
        text.split_whitespace().next(),
        Some(
            "qué"
                | "que"
                | "quel"
                | "quels"
                | "quelle"
                | "cuál"
                | "combien"
                | "cuánto"
                | "cuántos"
                | "cuántas"
                | "cuándo"
                | "quand"
                | "où"
                | "dónde"
                | "pourquoi"
                | "comment"
                | "en"
                | "à"
                | "por"
        )
    ) {
        required.retain(|w| {
            ![
                "es", "el", "la", "le", "les", "los", "de", "del", "du", "des", "au", "en", "est",
                "peut", "se", "une", "un", "sont", "son",
            ]
            .contains(&w.as_str())
        });
        if text.contains(" por ") && kind == Amount {
            required.remove("por");
        }
        if required.remove("plazo") || required.remove("durée") {
            kind = Duration;
        }
        if required.contains("precio") || required.contains("tarifa") {
            kind = Amount;
        }
        if text.contains("point de départ") {
            required.remove("point");
            kind = Place;
        }
        if required.contains("coût") {
            kind = Amount;
            if required.remove("individuel") {
                required.insert("personne".into());
            }
        }
    }

    (kind, required, head)
}

/// Some "what" forms demand a specific value even with no interrogative
/// qualifier, e.g. "what is the X fee?" still requires an amount.
pub(super) fn value_kind(text: &str, mut kind: Detail, required: &mut BTreeSet<String>) -> Detail {
    // A price may name the scope of an inclusion question, or the
    // predicate of a request for a billing unit. Neither asks for a sum.
    if ["what unit ", "which unit "]
        .iter()
        .any(|p| text.starts_with(p))
        && (required.contains("price") || required.contains("charge"))
    {
        required.remove("unit");
        if text.contains(" use to ") {
            required.remove("use");
        }
        return RateUnit;
    }
    if [
        "what comes with ",
        "what is included in ",
        "what is included with ",
    ]
    .iter()
    .any(|p| text.starts_with(p))
    {
        return Contents;
    }
    if (text.starts_with("how will ") || text.starts_with("how does "))
        && (text.contains(" let me know ")
            || text.contains(" notify me ")
            || text.contains(" inform me "))
    {
        for key in ["will", "let", "me", "know", "notify", "inform"] {
            required.remove(key);
        }
        return Notification;
    }
    if text.starts_with("how will ") && text.ends_with(" be delivered") && required.len() >= 3 {
        required.remove("will");
        required.remove("delivery");
        required.insert("#delivery-method".into());
        kind = Method;
    }
    if kind == Person && text.starts_with("who should i report ") && text.ends_with(" to") {
        kind = Recipient;
    }
    if kind == Any
        && required.contains("pay")
        && required.contains("method")
        && (text.starts_with("what payment ") || text.starts_with("which payment "))
    {
        required.remove("method");
        kind = PaymentMethod;
    }
    if kind == Amount && text.starts_with("how much notice ") {
        kind = Duration;
        if text.contains(" is needed ") || text.contains(" is required ") {
            required.remove("needed");
            required.remove("require");
        }
    }
    if text.starts_with("what ")
        && (required.contains("cost")
            || required.contains("pay") && text.contains(" pay for ")
            || text.starts_with("what does ") && required.contains("charge"))
    {
        kind = Amount;
    }
    if kind == Amount
        && text.contains(" claim for ")
        && required.len() > 2
        && required.remove("claim")
    {
        required.insert("allowance".into());
    }
    if kind == Any
        && (required.contains("maximum") || required.contains("minimum"))
        && required.remove("number")
    {
        kind = Count;
    }
    // In a request for a kind of item, "will accept" and
    // "accepts" refer to the same policy. Keep explicit time limits.
    if kind == Any
        && (text.starts_with("what kind of ") || text.starts_with("what type of "))
        && required.contains("accept")
        && required.len() >= 4
    {
        required.remove("will");
    }
    // Questions about a selection still require the act of selecting.
    if kind == Any && required.contains("choose") && required.len() > 3 {
        for class in ["material", "option", "type", "kind"] {
            required.remove(class);
        }
    }
    if kind == Any
        && (required.contains("budget") || required.contains("allowance"))
        && text.starts_with("what ")
    {
        kind = Amount;
    }
    if text.starts_with("quanto dura ") {
        kind = Duration;
        required.remove("quanto");
    }
    let event = required.iter().any(|w| {
        matches!(
            w.as_str(),
            "open" | "close" | "expire" | "arrive" | "depart" | "start" | "end" | "due"
        )
    });
    if kind == Any
        && required.contains("size")
        && (required.contains("maximum") || required.contains("minimum"))
    {
        kind = Size;
    }
    if kind == Any && event {
        if required.remove("time") {
            kind = Clock;
        } else if required.remove("date") {
            kind = Time;
        }
    }
    if kind == Any && required.contains("deadline") && required.len() > 1 {
        kind = Time;
    }
    if kind == Any
        && required
            .iter()
            .any(|w| matches!(w.as_str(), "period" | "duration"))
    {
        kind = Duration;
        // In a "what period does ... set" question the duration must be
        // evident in the quoted provision, irrespective of the main verb.
        if text.starts_with("what ") && text.ends_with(" set") {
            required.remove("set");
        }
    }
    if kind == Any
        && matches!(
            text.split_whitespace().last(),
            Some(
                "fee"
                    | "fees"
                    | "price"
                    | "cost"
                    | "rent"
                    | "salary"
                    | "deposit"
                    | "fine"
                    | "fare"
                    | "tax"
                    | "charge"
            )
        )
    {
        kind = Amount;
    }
    if kind == Any
        && (text.starts_with("what is ") || text.starts_with("what was "))
        && text.split_once(" for ").is_some_and(|(field, _)| {
            field.ends_with(" charge")
                || field.ends_with(" price")
                || field.ends_with(" fee")
                || field.ends_with(" cost")
        })
    {
        kind = Amount;
    }

    kind
}

pub(super) fn scope(
    text: &str,
    head: &str,
    mut kind: Detail,
    required: &mut BTreeSet<String>,
) -> (Detail, bool) {
    if matches!(kind, Time | Clock)
        && ["by when ", "by what date ", "by what time "]
            .iter()
            .any(|start| text.starts_with(start))
    {
        required.insert("deadline".to_owned());
    }
    // In a price question, "for one X" and "per X" express the
    // same denominator. Keep the unit itself in the required anchors.
    if kind == Amount && text.contains(" for one ") && required.remove("one") {
        required.insert("per".to_string());
    }
    if kind == Amount && text.contains(" raise for ") {
        required.insert("#proceeds".to_string());
    }
    if kind == Duration && text.contains("does it take to ") && required.len() > 2 {
        required.remove("take");
    }
    // For an endpoint request require a duration leading to the exact
    // requested state, not a duration during which it already holds.
    if kind == Duration {
        // A past filing date doesn't establish an obligation. Bind the
        // filing action to an explicit requirement in the source.
        if [" have to file ", " has to file ", " must file "]
            .iter()
            .any(|p| text.contains(p))
        {
            for key in ["file", "have", "has"] {
                required.remove(key);
            }
            required.insert("#must-submit".into());
        }
        if let Some((actor, _)) = text
            .strip_prefix("how long will ")
            .and_then(|body| body.split_once(" hold "))
        {
            required.remove("will");
            required.remove("hold");
            required.insert(super::super::lexicon::retention(actor));
        }
        if let Some(body) = text
            .strip_prefix("how long should i let ")
            .or_else(|| text.strip_prefix("how long must i let "))
        {
            let action = body
                .split_once(" before ")
                .map_or(body, |(action, _)| action);
            if let Some((subject, state)) = action.rsplit_once(' ') {
                required.remove("let");
                required.insert(super::super::lexicon::transition(subject, state));
            }
        }
        for (start, link) in [("how long before ", "before"), ("how long until ", "until")] {
            if let Some(body) = text.strip_prefix(start) {
                if let Some((subject, state)) =
                    body.split_once(" is ").or_else(|| body.split_once(" are "))
                {
                    if state.chars().all(char::is_alphabetic) && required.len() >= 3 {
                        required.remove(link);
                        required.insert(super::super::lexicon::transition(subject, state));
                    }
                }
            }
        }
        if let Some((borrower, rest)) = text
            .strip_prefix("how long can ")
            .and_then(|s| s.split_once(" keep "))
        {
            if let Some((item, lender)) = rest.split_once(" from ") {
                required.remove("keep");
                required.remove("from");
                required.insert(super::super::lexicon::loan(lender, item, borrower));
            }
        }
    }
    if kind == Count {
        if let Some((noun, _)) = head.split_once(" can ride in ") {
            if noun.chars().all(char::is_alphabetic) {
                required.remove("ride");
                required.insert(format!("#capacity:{}", lemma(noun)));
            }
        }
    }
    // Duration of the action, not permission to take an object. Retain a
    // duration predicate even when the statement uses "lasts" or "runs".
    if kind == Duration
        && text.starts_with("how long does ")
        && text.ends_with(" take")
        && required.len() > 1
    {
        required.remove("take");
        required.insert("elapsed".into());
    }
    if kind == Amount
        && text.contains(" does each ")
        && text.contains(" get ")
        && (required.contains("budget") || required.contains("allowance"))
    {
        required.remove("get");
    }
    let period = kind == Duration && (required.contains("period") || required.contains("duration"));
    if kind == Duration && required.len() > 2 && !required.contains("loan") {
        // A duration can directly modify a noun ("a six-month lease").
        required.remove("period");
    }
    // Light verbs in temporal questions can differ between a request
    // and its corresponding obligation ("receive" vs "provide").
    if kind == Duration && required.len() >= 3 {
        for verb in ["receive", "provide", "obtain"] {
            required.remove(verb);
        }
    }
    if matches!(kind, Place | Amount | Count) && required.len() > 2 {
        // Place prepositions can move when a scoped "at X" becomes
        // the grammatical subject. The name of X remains mandatory.
        required.remove("at");
    }
    // Inverse direction: "one X borrow from Y" / "Y lends per X".
    // Demand both a lender and a per-borrower scope in the source.
    if kind == Count
        && text.contains(" borrow from ")
        && required.contains("one")
        && required.len() > 4
    {
        for k in ["borrow", "from", "one"] {
            required.remove(k);
        }
        required.extend(["lend".to_owned(), "per".to_owned()]);
    }
    if kind == Place && head.trim().starts_with("can i find ") {
        required.remove("find");
    }
    if text.starts_with("which ") && text.contains(" takes ") && required.len() >= 4 {
        // A container or destination can be stated with a preposition.
        required.remove("take");
        kind = Place;
    }
    if matches!(kind, Clock | Time | Duration | Frequency | Person | Place) && required.len() > 1 {
        // Preserve "under" in spatial and threshold comparisons.
        if required.iter().any(|w| w.contains(':')) {
            required.remove("under");
        }
        required.remove("must");
    }
    if kind == Any && text.starts_with("what ") {
        if required.contains("date") {
            kind = Time;
        }
        if ["number", "code", "reference", "id"]
            .iter()
            .any(|id| required.contains(*id))
        {
            kind = Identifier;
        }
    }

    (kind, period)
}

pub(super) fn selection(
    text: &str,
    head: &str,
    mut kind: Detail,
    required: &mut BTreeSet<String>,
) -> (Detail, Option<String>) {
    let selection = if (text.starts_with("à quel ")
        || text.starts_with("à quelle ")
        || text.starts_with("en qué "))
        && kind == Any
    {
        head.split_whitespace()
            .next()
            .map(|word| lemma(word).to_owned())
    } else if text.starts_with("por qué ") && head.contains(" se ") {
        // Spanish "por qué <noun> se ..." requests a choice of route.
        kind = Any;
        head.split_whitespace()
            .next()
            .map(|word| lemma(word).to_owned())
    } else if kind == Any {
        text.strip_prefix("which ")
            .and_then(|body| body.split_whitespace().next())
            .map(|word| lemma(word).to_owned())
    } else {
        None
    };
    // A locative "which" question can also be answered by the
    // inverse construction: "X has Y" / "Y is on X". Require a
    // distinguishing label on the location as well as the relation.
    let mut selection = selection;
    if let Some((label, _)) = text
        .strip_prefix("which ")
        .and_then(|q| q.split_once(" has "))
    {
        if let Some(head) = label.split_whitespace().last().filter(|w| {
            matches!(
                *w,
                "level" | "floor" | "shelf" | "platform" | "zone" | "row" | "aisle"
            )
        }) {
            selection = Some(head.to_owned());
            kind = Place;
            required.remove("has");
        }
    }

    (kind, selection)
}

/// Stop a nominal target at the first auxiliary or preposition. For
/// "how many X does Y own", a number describing Y cannot answer for X.
pub(super) fn target(head: &str, kind: Detail, required: &BTreeSet<String>) -> BTreeSet<String> {
    if matches!(kind, Count | Size | Color) {
        // Without an auxiliary the head can include an entire active
        // clause ("how many volunteers planted trees"). A number before
        // the object is not a count of the subject. Require the first
        // nominal word after the number in this form. The rest of the
        // subject and predicate still have to match the assertion.
        const AUX: &[&str] = &[
            "did", "does", "do", "is", "are", "were", "was", "can", "could", "must", "should",
            "will", "may", "has", "have", "had",
        ];
        if kind == Count
            && !head
                .split_whitespace()
                .any(|w| AUX.contains(&w) || w == "number")
        {
            if let Some(first) = head.split_whitespace().next() {
                let anchor = keywords(first);
                if !anchor.is_empty() {
                    return anchor;
                }
            }
        }
        let nouns = head
            .split_once("number of ")
            .map_or(head, |(_, rest)| rest)
            .split_whitespace()
            .take_while(|w| {
                !(kind == Count && AUX.contains(w)
                    || [
                        "did", "does", "do", "can", "could", "must", "should", "will", "of", "per",
                        "from", "for", "in", "at", "to",
                    ]
                    .contains(w))
            })
            .collect::<Vec<_>>()
            .join(" ");
        let nouns = keywords(&nouns);
        if nouns.is_empty() {
            required.clone()
        } else {
            nouns
        }
    } else {
        BTreeSet::new()
    }
}
/// Keep the interrogative's grammatical target apart from its scope.
fn interrogative(text: &str) -> (Detail, String, String) {
    let phrases: &[(Detail, &[&str])] = &[
        (
            Temperature,
            &["what temperature", "at what temperature", "how hot"],
        ),
        (Repetitions, &["how many times"]),
        (
            Duration,
            &[
                "how much time",
                "how long",
                "how soon",
                "how quickly",
                "combien de temps",
                "wie lange",
                "cuánto tiempo",
                "por cuánto tiempo",
                "quanto tempo",
                "per quanto tempo",
            ],
        ),
        (
            Count,
            &["how many", "combien de", "wie viele", "cuántos", "cuántas"],
        ),
        (
            Amount,
            &[
                "how much",
                "cuánto cuesta",
                "combien coûte",
                "wie viel kostet",
                "quanto costa",
            ],
        ),
        (
            Clock,
            &[
                "at what time",
                "what time",
                "by what time",
                "a qué hora",
                "um wie viel uhr",
                "à quelle heure",
                "a che ora",
                "a que horas",
            ],
        ),
        (
            Time,
            &[
                "when",
                "which day",
                "which days",
                "what day",
                "what date",
                "on what date",
                "on which day",
                "on what day",
                "by when",
                "by what date",
                "in quale giorno",
                "welke dag",
                "wanneer",
                "qué día",
                "quel jour",
                "cuándo",
                "wann",
                "quand",
                "quando",
            ],
        ),
        (Frequency, &["how often", "how frequently"]),
        (Size, &["what size", "which size"]),
        (
            Method,
            &["comment", "how do", "how can", "how should", "how to"],
        ),
        (
            Cause,
            &[
                "what triggers",
                "what causes",
                "what can cause",
                "what can trigger",
            ],
        ),
        (Reason, &["why", "pourquoi", "por qué", "warum"]),
        (Place, &["where", "dónde", "où", "wo", "onde", "dove"]),
        (
            Color,
            &["what color", "what colour", "which colour", "which color"],
        ),
        (
            Person,
            &[
                "who", "whose", "à qui", "a quién", "wer", "quién", "qui", "quem", "chi",
            ],
        ),
        (
            Any,
            &[
                "en qué tipo de",
                "qué tipo de",
                "quel type de",
                "en qué",
                "à quel",
                "à quelle",
                "what type of",
                "what kind of",
                "which type of",
                "which kind of",
                "qué",
                "que",
                "cuál",
                "quels",
                "quelle",
                "quel",
                "welche",
                "welcher",
                "was ist",
                "qual",
                "cosa",
            ],
        ),
    ];
    let (prefix, body) = text.split_once(", ").unwrap_or(("", text));
    for &(detail, starts) in phrases {
        for &start in starts {
            if let Some(rest) = body.strip_prefix(start).and_then(|s| s.strip_prefix(' ')) {
                return (detail, format!("{prefix} {rest}"), rest.to_owned());
            }
        }
    }
    (Any, text.to_owned(), body.to_owned())
}
