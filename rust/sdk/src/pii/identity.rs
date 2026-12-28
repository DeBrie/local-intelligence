//! Personal references in prose. Capitalization identifies a candidate, but
//! the surrounding words must supply evidence about a person or an address.
use regex::Regex;
use std::sync::LazyLock;

const PROPER: &str = r"[\p{Lu}\p{Lt}]['’‐‑-]?[\p{L}\p{M}]+(?:['’‐‑-][\p{L}\p{M}]+)*";
const PLACE: &str =
    r"(?:St\. )?\p{Lu}[\p{L}\p{M}'’‐‑-]+(?: (?:de |del |la |of )?\p{Lu}[\p{L}\p{M}'’‐‑-]+){0,3}";
const POSTCODE: &str =
    r"(?:[A-Z]{1,2}\d[A-Z0-9]? ?\d[A-Z]{2}|[A-Z]\d[A-Z] ?\d[A-Z]\d|\d{4,7}(?:-\d{4})?)";

static NAMES: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    let name = format!(
        r"(?:{PROPER})(?:[ \t]+(?:\p{{Lu}}\.|van|von|de|der|da|di|del|dos|la|al|{PROPER})){{0,4}}"
    );
    let relative = concat!(
        r"(?:my|her|his|their|our) (?:(?:youngest|eldest|oldest|younger|older|twin|adopted) )?(?:wife|husband|partner|spouse|mother|father|sister|",
        r"brother|son|daughter|guardian|caregiver|carer|doctor|nurse|therapist)"
    );
    let personal = concat!(
        r"(?:current |personal |preferred |home |mobile |work )?(?:phone|telephone|",
        r"email|address|blood|medical|health|passport|social security|bank|insurance|",
        r"age|date of birth|dob|diagnosis|prescription|religious|political|employment|",
        r"occupation|gender|sexual|marital|fitness|contact|communication|evaluation|mac address)"
    );
    let biography = concat!(
        r"can be (?:reached|contacted)|resides|lives in|works as|was born|",
        r"was (?:diagnosed|admitted|prescribed)|has been (?:diagnosed|receiving treatment)|",
        r"identifies as|practi[cs]es (?:a |an )?\p{L}+ (?:faith|religion)|",
        r"is (?:an? )?\d{1,3}[ ‐‑-]years?"
    );
    let age = r"(?:aged? \d{1,3}|(?:an? )?\d{1,3}[ ‐‑-]years?[ ‐‑-]old)";
    [
        format!(r"\b(?i:hi|hello|hey|good morning|good afternoon|good evening|i,|i am|i['’]m) +({name})[,，]"),
        // Lowercase handles need a direct personal message, since an
        // arbitrary word following a greeting may address a whole group.
        String::from(r"(?i)\b(?:hi|hello|hey|dear) +(@?[a-z][a-z0-9_.-]{2,31}), +(?:your |don['’]t forget your |remember your |you have |we received your )"),
        format!(r"\b(?i:my name is|call me|goes by|{relative}|(?:medical|lab|pathology) report for),? +({name})\b"),
        format!(r"\b(?i:i am|i['’]m|spoke (?:with|to)|met with|my friend|my colleague) +({PROPER} +{name})\b"),
        format!(r"\b(?i:put|write|print) +({PROPER} +{name}) +(?i:on (?:the |my )?(?:envelope|mailing label|parcel|package))\b"),
        format!(r"\b({name})['’]s (?i:{personal})\b"),
        format!(r"\b({name})(?:, {age}| (?i:{biography}))\b"),
    ]
    .into_iter()
    .map(|s| Regex::new(&s).unwrap())
    .collect()
});

fn names(text: &str, emit: &mut impl FnMut(usize, usize, &'static str)) {
    static GENERIC: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i)\b(?:we|you|he|she|they|it|who|this|that|my|our|his|her|their|the|",
            r"patient|applicant|customer|client|employee|resident|member|user|student|",
            r"team|support|everyone|everybody|friends|folks|people|readers|guests|students|staff|members|all|there|world|company|service|services|office|",
            r"project|version|sales|marketing|product|release|system|software|report|department|",
            r"monday|tuesday|wednesday|thursday|friday|saturday|sunday)\b"
        ))
        .unwrap()
    });
    for rule in NAMES.iter() {
        for captures in rule.captures_iter(text) {
            let m = captures.get(1).unwrap();
            if !GENERIC.is_match(m.as_str()) {
                emit(m.start(), m.end(), "person");
            }
        }
    }
}

// Start only after a recognized street or a residential location. Limit the
// number of comma-separated components so we don't consume a whole record.
pub(super) fn locality_end(text: &str, mut end: usize) -> usize {
    static NEXT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(
            r"^(?:[ \t]*,[ \t]+(?:in (?:the )?)?| in (?:the )?){PLACE}\b"
        ))
        .unwrap()
    });
    static POST: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(&format!(r"^,? +(?:[A-Z]{{2}} +)?{POSTCODE}\b")).unwrap());
    for _ in 0..3 {
        if let Some(post) = POST.find(&text[end..]) {
            return end + post.end();
        }
        let Some(place) = NEXT.find(&text[end..]) else {
            break;
        };
        let after = end + place.len();
        if text[after..].starts_with([':', '=', '@']) {
            break;
        }
        end = after;
    }
    POST.find(&text[end..]).map_or(end, |m| end + m.end())
}

static ADDRESSES: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    let residence = concat!(
        r"resid(?:es?|ing|ed) in|resident of|liv(?:es?|ing|ed) in|staying in|",
        r"born in|grew up in|(?:i|we|she|he|they|mum|mom|dad|grandma|grandpa|nan|grandad)(?: has| have)? moved (?:to|into)|hometown is|place of birth is"
    );
    let prefix = r"(?i:rue|rua|avenida|ul\.|ulitsa|ulica|calle|jalan|av\.|avenue|chemin|boulevard)";
    // Include a unit or room when the text explicitly places a resident
    // there. A generic meeting room or a numbered exhibit isn't sufficient.
    let lodging = r"(?i:liv(?:e|es|ing|ed)|stay(?:s|ed|ing)?|resid(?:e|es|ing|ed)|booked|checked) (?:in|at|into)";
    let unit = r"(?i:apartment|apt\.?|room|suite|unit|flat|cabin) [#]?[A-Za-z]?\d{1,6}[A-Za-z]?";
    let number = r"(?:[Nn]o\.? *)?\d{1,6}[A-Za-z]?";
    [
        // A unit plus a separate numbered street can occur without a
        // residential verb, for example in a delivery instruction.
        format!(r"\b({unit},? +{number} +{PLACE} +(?i:street|st|road|rd|court|ct|avenue|ave|drive|dr|place|pl|square|lane|ln|way|close|terrace|boulevard|blvd))\b"),
        format!(r"\b{lodging} (?:the )?({unit}(?:(?: at | in |,? )(?:the )?(?:{number} )?{PLACE})?)\b"),
        format!(r"\b(?i:i am|we are|i['’]m|we['’]re|they are|she is|he is) in ({unit} (?:at|in) (?:the )?{PLACE} (?i:hotel|inn|hostel|motel|lodge|resort|hospital))\b"),
        format!(r"\b((?:Via|VIA|{prefix}) (?:(?:da|das|do|dos|de|del|des|du|la) )?{PLACE},? +{number})\b"),
        format!(r"\b((?i:plot )?[Nn]o\.? *\d{{1,6}}[A-Za-z]?, +{PLACE} +{PROPER})\b"),
        format!(r"\b(?i:resid(?:es?|ing) at|liv(?:es?|ing) at|home address is|located at) +({PLACE},? +{number})\b"),
        format!(r"\b(?i:{residence}) +(?:the )?(?:(?:city|state|county|province|country) of )?({PLACE})\b"),
    ]
    .into_iter()
    .map(|s| Regex::new(&s).unwrap())
    .collect()
});

pub(super) fn scan(text: &str, mut emit: impl FnMut(usize, usize, &'static str)) {
    names(text, &mut emit);
    // Calendar expressions after "born in" and "live in" are not places.
    static NON_PLACE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i)^(?:january|february|march|april|may|june|july|august|september|",
            r"october|november|december|spring|summer|autumn|winter|fall|production|",
            r"staging|development|beta|version|chapter|section|figure|table|appendix)\b"
        ))
        .unwrap()
    });
    for rule in ADDRESSES.iter() {
        for captures in rule.captures_iter(text) {
            let value = captures.get(1).unwrap();
            if !NON_PLACE.is_match(value.as_str()) {
                emit(value.start(), locality_end(text, value.end()), "address");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn personal_cues_preserve_prose_and_unicode_offsets() {
        for (before, value, after) in [
            ("Hey ", "az_r12", ", your order has shipped."),
            ("Hello ", "Aïsha", ", how are you?"),
            ("My brother ", "José M. de León", " is coming."),
            ("Our older daughter ", "Naïma", " is arriving."),
            ("", "Anne-Marie O’Connell", "’s mobile phone is off."),
            ("", "Mina", " can be reached by email."),
            ("I’m ", "Nia", ", a librarian."),
            ("", "Zoë Liu", ", a 34-year-old librarian, applied."),
            ("We spoke with ", "Evan Chen", " today."),
            ("Please write ", "Amal Kim", " on the mailing label."),
        ] {
            let text = format!("✨ {before}{value}{after}");
            let mut found = vec![];
            scan(&text, |s, e, k| found.push((k, &text[s..e])));
            assert_eq!(found, [("person", value)], "{text}");
        }
    }

    #[test]
    fn residential_locations_stop_at_clause_and_field_boundaries() {
        for (before, value, after) in [
            ("They live in ", "Santa Fe, NM, 87501", " with two dogs."),
            (
                "We're in ",
                "suite 16 at the Palm River Resort",
                " until Monday.",
            ),
            (
                "Grandma has moved into ",
                "Northway Court",
                " for the winter.",
            ),
            (
                "I'm staying in ",
                "room 215 at the Oak Inn",
                " through Friday.",
            ),
            ("We live in ", "flat 4C at 34 Quarry Hill", " with our cat."),
            (
                "Deliver to ",
                "Apt 9, 55 Rose Lane, York YO1 1AA",
                " today.",
            ),
            ("I am a resident of the ", "United Kingdom", "."),
            (
                "We lived in the city of ",
                "St. Paul, MN",
                " until recently.",
            ),
            (
                "The patient resides at ",
                "Prinsengracht 120, Amsterdam",
                ", Phone: unavailable",
            ),
            ("Send to ", "Rua das Palmeiras, 31, São Paulo", "."),
            ("I moved to ", "São José, Brazil", " last May."),
            ("Address: ", "Jalan Anggrek No.42", "\nPostal instructions"),
            ("At ", "Plot No. 51, Green Park", "."),
        ] {
            let text = format!("📫 {before}{value}{after}");
            let mut found = vec![];
            scan(&text, |s, e, k| found.push((k, &text[s..e])));
            assert_eq!(found, [("address", value)], "{text}");
        }
        let text = "22 Oak Street, Denver, CO 80204, subject to inspection.";
        assert_eq!(
            &text[..locality_end(text, "22 Oak Street".len())],
            "22 Oak Street, Denver, CO 80204"
        );
    }

    #[test]
    fn ordinary_titles_greetings_and_schedules_remain_public() {
        for text in [
            "Hey folks, your course starts tomorrow.",
            "Hello World! Hi Team, the release is live in April.",
            "The file lives in Production. See the example located at Figure 2.",
            "Read via Windows 11. The application moved to Pending.",
            "The service can be reached by email.",
            "She works as a chef. Our client’s medical records are missing.",
            "We met with Customer Support and discussed the contract.",
            "Map of Denver, Colorado. Event tickets, 25 per guest.",
            "The patient was born in May.",
        ] {
            scan(text, |s, e, k| {
                panic!("unexpected {k}: {} in {text}", &text[s..e])
            });
        }
    }
}
