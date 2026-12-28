//! A generic party or role in a contract isn't a personal disclosure by itself.
//! Require a relationship to a named individual, a direct assertion about the
//! person, or a personal nomination. Never infer who an unnamed counterparty is.
use super::{pattern, subject, LazyLock, Regex, NAME, WORD};

pub(super) fn scan(text: &str, emit: &mut impl FnMut(usize, usize, &'static str)) {
    static LINKS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
        let person = subject();
        let party = r"(?:account holder|borrower|lender|guarantor|policyholder|beneficiary|trustee|investor|caregiver)";
        let provider = r"(?:maintenance|health(?:care| care)|care|childcare|service|medical|insurance) provider";
        let kin = r"(?:spouse|partner|husband|wife|daughter|son|mother|father|sibling|brother|sister|child|parent)";
        vec![
            pattern(&format!(r"{NAME} {NAME}, (?:the |an? )?({party}),")),
            pattern(&format!(
                r"(?:the|my|his|her|their) ({provider}), {NAME}(?: {NAME})?, (?:who|whose|was|is|has)\b"
            )),
            pattern(&format!(
                r"(?:{NAME}|{person}) (?:is|was|am|are|were) (?:an?|the) ({provider}) (?:for|at|with)\b"
            )),
            pattern(&format!(
                r"{person} (?:is|am|was|are|were) (?:now |currently )?(employed) (?:part|full)[ ‐‑-]time\b"
            )),
            pattern(&format!(
                r"{person} (?:is|am|was|are|were) (?:an?|the) ({party}) (?:under|on|of) (?:my|his|her|their|the|a) (?:health |medical |insurance |pension |retirement )?(?:plan|policy|account|trust|scheme)\b"
            )),
            pattern(&format!(
                r"(?:add|list|name|designate|nominate|appoint)(?:s|d|ed|ing)? (?:my|his|her|their) ({kin}) as (?:an?|the|my|his|her|their) (?:primary |sole |joint |contingent )?{party}\b"
            )),
            pattern(
                r"(?:him|her|them|me) an? (?:strong |likely |leading )?(candidate) for (?:the )?(?:upcoming |next |local |general )?elections?\b",
            ),
            pattern(&format!(
                r"(?:has|had) been an? (?:notable|leading|prominent|key) figure in the ({WORD}(?: {WORD}){{0,2}}) (?:scene|industry|sector)\b"
            )),
        ]
    });
    for rule in LINKS.iter() {
        for cap in rule.captures_iter(text) {
            let value = cap.get(1).unwrap();
            emit(value.start(), value.end(), "custom");
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn personal_connections() {
        for (text, expected) in [
            ("Mika Hart, the guarantor, signed in person.", "guarantor"),
            ("My care provider, Lou Hart, was present.", "care provider"),
            (
                "Nia is a medical provider for the practice.",
                "medical provider",
            ),
            ("My father was employed part-time.", "employed"),
            ("I am the beneficiary of her pension plan.", "beneficiary"),
            ("I nominated my brother as the sole trustee.", "brother"),
            (
                "That made her a leading candidate for the election.",
                "candidate",
            ),
            (
                "He has been a key figure in the textile industry.",
                "textile",
            ),
        ] {
            let mut found = Vec::new();
            super::scan(text, &mut |a, b, _| found.push(&text[a..b]));
            assert_eq!(found, [expected], "{text}");
        }
    }

    #[test]
    fn generic_relationships() {
        for text in [
            "The borrower has to notify the lender.",
            "The plan beneficiary number is printed on the back.",
            "A provider for the company is needed.",
            "Add a spouse as a beneficiary using the form.",
            "They are a service provider to the whole region.",
            "The candidate for the election will be announced shortly.",
            "The figure in the industry report is incorrect.",
            "This is employed full-time by the software.",
        ] {
            super::scan(text, &mut |_, _, _| panic!("masked {text}"));
        }
    }
}
