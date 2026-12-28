//! Personal account balances, debits and household finances. Require both
//! a monetary value and a link to the individual, even for a percentage.
use super::{pattern, LazyLock, Regex};

// A percentage in a prospectus is public. Require an actual client identifier,
// an investment profile and a return target within the same local window.
fn targets(text: &str, emit: &mut impl FnMut(usize, usize, &'static str)) {
    static TARGET: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r"(?:annual |annualized |annualised |target |expected )?returns?(?: (?:of|between) |[ \t]*:[ \t]*)([0-9]{1,3}(?:[.,][0-9]+)?%?[ \t]*(?:[-–—]|to|and)[ \t]*[0-9]{1,3}(?:[.,][0-9]+)?%)",
        )
    });
    static ID: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r"(?:customer|client|investor) (?:id|number)(?:\*\*)?[ \t:#]+[a-z0-9-]*[0-9][a-z0-9-]*\b",
        )
    });
    static PROFILE: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r"(?:investment (?:objectives?|profile|strategy|time horizon)|risk tolerance|portfolio goals?)\b",
        )
    });
    static GOAL: LazyLock<Regex> = LazyLock::new(|| {
        pattern(r"(?:expected returns?|target returns?|aim for|targeting|seeking)\b")
    });
    for found in TARGET.captures_iter(text) {
        let value = found.get(1).unwrap();
        let start = text.floor_char_boundary(value.start().saturating_sub(1200));
        let context = &text[start..value.start()];
        let near = context.floor_char_boundary(context.len().saturating_sub(160));
        if GOAL.is_match(&context[near..]) && ID.is_match(context) && PROFILE.is_match(context) {
            emit(value.start(), value.end(), "financial");
        }
    }
}

pub(super) fn scan(text: &str, emit: &mut impl FnMut(usize, usize, &'static str)) {
    static MONEY: LazyLock<Vec<Regex>> = LazyLock::new(|| {
        let amount =
            r"(?:\p{Sc}|usd|eur|gbp|aud|cad|nzd|chf|inr|jpy|sgd|zar)[ \t]*[0-9]+(?:[.,][0-9]+)*";
        let owner = r"(?:my|his|her|their|our)";
        let account =
            r"(?:(?:bank|current|checking|savings|personal|joint|credit|debit) )?(?:account|card)";
        let period = r"(?:a|per|each|every) (?:week|fortnight|month|year)";
        // The amount may come first. A leading word boundary would drop a
        // currency symbol at the start of a sentence or after whitespace.
        let linked = |tail: &str| {
            Regex::new(&format!(
                r"(?i)(?:^|[^\w.,])({amount}) {tail} {owner} {account}\b"
            ))
            .unwrap()
        };
        vec![
            linked(r"(?:(?:outstanding|unpaid|remaining) )?(?:balance|debt|overdraft) (?:on|in)"),
            linked(
                r"(?:(?:(?:booking|service|annual|monthly|delivery) )?(?:fee|charge|payment|deposit) )?(?:came off|was (?:taken|debited|deducted) from|was charged to)",
            ),
            pattern(&format!(
                r"{owner} (?:annual |monthly )?(?:household|family) income (?:is|was|comes to|amounts to) ({amount}(?: {period})?)\b"
            )),
            pattern(&format!(
                r"{owner} ((?:sole|only) (?:source of )?income (?:is|was) (?:an? )?(?:(?:weekly|monthly|annual|state|private|disability) ){{0,2}}(?:pension|allowance|benefit|salary) of {amount}(?: {period})?)\b"
            )),
        ]
    });
    if text.contains('%') {
        targets(text, emit);
    }
    for found in MONEY.iter().flat_map(|rule| rule.captures_iter(text)) {
        let value = found.get(1).unwrap();
        emit(value.start(), value.end(), "financial");
    }
}

#[cfg(test)]
mod tests {
    use super::scan;

    #[test]
    fn personal_financial_values() {
        for (text, expected) in [
            ("A $91.55 unpaid balance on her credit card was reported.", "$91.55"),
            ("£82 was taken from my checking account.", "£82"),
            ("The €39 service fee came off his debit card.", "€39"),
            ("Their family income was GBP 29,500 per year.", "GBP 29,500 per year"),
            ("Her sole income is a state pension of £355 each week.", "sole income is a state pension of £355 each week"),
            ("Investment profile\n**Client ID**: CL-3890\nExpected returns\nAim for an annual return of 3.5–6%.", "3.5–6%"),
            ("Investor number: 45012. Risk tolerance: medium. Target returns of 4% to 8%.", "4% to 8%"),
        ] {
            let mut hits = Vec::new();
            scan(text, &mut |a,b,_| hits.push(&text[a..b]));
            assert_eq!(hits, [expected], "{text}");
        }
    }

    #[test]
    fn public_financial_terms() {
        for text in [
            "The £80 booking fee is payable by credit card.",
            "A $25 balance on the account is required.",
            "Median family income was £52,000 a year.",
            "Investment strategy. Expected returns of 4–8%.",
            "Client ID: _____. Investment profile. Target returns of 1–5%.",
            "Customer ID 4583. Aim for an annual return of 4–9%.",
            "Client ID 4629. Investment strategy. Last year's annual return of 4–6%.",
        ] {
            scan(text, &mut |_, _, _| panic!("masked {text}"));
        }
    }
}
