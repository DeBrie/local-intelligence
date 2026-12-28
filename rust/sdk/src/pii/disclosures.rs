//! Explicit self-disclosures and personal attributes in running prose.
//! A job title in a manual or a language in a timetable is not sufficient.
//! Do not infer any attributes from a person's name or address.
use regex::Regex;
use std::sync::LazyLock;

// Match the value alone. Stop before a new clause, date or organization.
// The limits keep incomplete punctuation from consuming a whole paragraph.
static PROSE: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    let subject = r"(?:i|he|she|they|we|the (?:patient|applicant|employee|client|respondent))";
    let copula = r"(?:i am|i['’]m|he is|she is|they are|we are|the (?:patient|applicant|employee|client|respondent) is)";
    let role = concat!(
        r"(?:engineer|manager|assistant|worker|officer|analyst|consultant|",
        r"technician|specialist|administrator|coordinator|developer|designer|",
        r"scientist|architect|accountant|mechanic|teacher|instructor|professor|",
        r"nurse|doctor|physician|surgeon|therapist|carer|lawyer|attorney|",
        r"driver|electrician|plumber|chef|cashier|clerk|receptionist|",
        r"director|supervisor|salesperson|contractor|freelancer|student)"
    );
    let word = r"[\p{L}][\p{L}\p{M}'’‐‑-]*";
    let title = format!(r"(?:{word}[ \t]+){{0,4}}?{role}");
    let degree = r"(?:high school diploma|(?:associate|bachelor|master)(?:['’]s(?: degree)?|s? degree)|doctorate|ph\.?d\.?|doctoral degree|vocational certificate)";
    let status = r"(?:self[ -]employed|unemployed|retired|(?:fully |partially )?employed|working (?:part|full)[ -]time|on maternity leave|on disability leave)";
    [
        format!(r"{copula} (?:currently )?(?:an? )?({status})"),
        format!(r"{copula} (?:currently )?an? ({title})"),
        format!(r"{subject} (?:worked|serve|serves) (?:currently )?as an? ({title})"),
        format!(r"(?:my|his|her|their|the (?:patient|applicant|employee)['’]s) (?:current )?(?:job title|occupation|profession|position|role) (?:is|was) (?:an? )?({title})"),
        format!(r"{subject} (?:hold|holds|earned|completed|have|has|obtained) (?:an? )?({degree})"),
        format!(r"{subject} (?:identify|identifies|identified) as (?:an? )?({word}(?:[ \t]+{word}){{0,2}})"),
        format!(r"{subject} (?:speak|speaks|spoke|grew up speaking|was raised speaking|am fluent in|is fluent in) ((?-i:\p{{Lu}}[\p{{L}}\p{{M}}-]+(?: (?:Sign Language|Creole|Chinese|Arabic))?))"),
        format!(r"{subject} (?:am|is|are|was|were) (?:registered as )?an? ({word}(?:[ \t]+{word}){{0,2}}) (?:voter|supporter)"),
        format!(r"{subject} (?:practices?|practises?|converted to) ((?-i:\p{{Lu}}[\p{{L}}-]+(?: [\p{{Lu}}][\p{{L}}-]+)?))"),
    ].into_iter().map(|pattern| Regex::new(&format!(r"(?i)\b{pattern}\b")).unwrap()).collect()
});

pub(super) fn scan(text: &str, mut emit: impl FnMut(usize, usize, &'static str)) {
    for rule in PROSE.iter() {
        for found in rule.captures_iter(text) {
            let value = found.get(1).unwrap();
            let mut len = value.len();
            for (i, word) in value.as_str().match_indices(char::is_whitespace) {
                let next = value.as_str()[i + word.len()..]
                    .split_whitespace()
                    .next()
                    .unwrap_or("");
                if matches!(
                    next.to_ascii_lowercase().as_str(),
                    "and" | "but" | "who" | "with" | "on" | "at" | "since"
                ) {
                    len = i;
                    break;
                }
            }
            emit(value.start(), value.start() + len, "custom");
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn explicit_attributes_stop_at_clause_boundaries() {
        for (text, expected) in [
            (
                "🌿 She is a biomedical engineer at the clinic.",
                "biomedical engineer",
            ),
            ("I'm currently self-employed.", "self-employed"),
            (
                "The applicant holds a master's degree in law.",
                "master's degree",
            ),
            (
                "They speak American Sign Language fluently.",
                "American Sign Language",
            ),
            ("I identify as non-binary and live nearby.", "non-binary"),
            ("He is a Green Party voter.", "Green Party"),
            ("She practises Buddhism.", "Buddhism"),
        ] {
            let mut found = vec![];
            super::scan(text, |start, end, _| found.push(&text[start..end]));
            assert_eq!(found, [expected], "{text}");
        }
    }

    #[test]
    fn ordinary_references_are_unchanged() {
        for text in [
            "Full-time positions start on Monday.",
            "The engineer will arrive at 09:00.",
            "The course is in French.",
            "They speak weekly at the conference.",
            "We have a master key.",
            "I am a member of the book club.",
            "Call the office manager.",
            "Please identify as required.",
        ] {
            super::scan(text, |_, _, _| panic!("masked {text}"));
        }
    }
}
