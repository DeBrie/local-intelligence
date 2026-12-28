//! Shared by the offline fitter and SDK. Never use document identity, corpus
//! membership or exact questions as model inputs.

#[derive(Clone, Copy)]
pub(super) struct Score {
    pub passage: f64,
    pub sentence: f64,
    pub similarity: f64,
}

fn words(input: &str) -> Vec<&str> {
    input
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect()
}

fn member(w: &str, list: &str) -> bool {
    list.split_ascii_whitespace().any(|k| k == w)
}

fn number(word: &str) -> bool {
    word.chars().any(|c| c.is_ascii_digit())
        || member(
            word,
            concat!(
        "zero one two three four five six seven eight nine ten eleven twelve dozen thirteen ",
        "fourteen fifteen sixteen seventeen eighteen nineteen twenty thirty forty fifty sixty ",
        "hundred thousand half quarter"
    ),
        )
}

fn key(word: &str) -> &str {
    ["ing", "es", "ed", "s"]
        .iter()
        .find_map(|s| word.strip_suffix(s).filter(|v| v.len() >= 4))
        .unwrap_or(word)
}

fn function_word(word: &str) -> bool {
    member(
        word,
        concat!(
            "a an the when what where how who which why is are was were did do does can could ",
            "would must should will i my you your they their this these those we us at of in on ",
            "to for from with have has be its it if as by that me myself get and or many much ",
            "long need there any please ought like"
        ),
    )
}

fn schedule(word: &str) -> bool {
    member(word.trim_end_matches('s'),concat!(
        "monday tuesday wednesday thursday friday saturday sunday daily weekly monthly ",
        "annual annually weekend weekday morning afternoon evening night noon midnight dawn ",
        "january february march april may june july august september october november december am pm"
    ))
}

// A matching subject still needs the requested value. Distinguish missing
// numeric/time evidence from open-ended requests for a name or procedure.
fn expectations(question: &[&str], answer: &[&str], text: &str) -> (bool, bool) {
    let has_number = answer.iter().any(|w| number(w) && !question.contains(w));
    let period = answer.iter().any(|w| {
        member(
            w.trim_end_matches('s'),
            "minute day week month hour year second fortnight night",
        )
    });
    let timed = text.contains(':') && has_number
        || answer.iter().any(|w| schedule(w) && !question.contains(w));
    let money = text.contains(['£', '$', '€', '₹', '¥', '%'])
        || answer
            .iter()
            .any(|w| member(w, "pounds dollars euros usd free waived nothing zero"));
    let price_question = question
        .iter()
        .any(|w| member(w, "fee price cost charge rent deposit fare salary amount"));
    let expected = match question {
        ["how", "much", ..] => money || has_number && !price_question,
        ["what" | "which", ..] if price_question => money,
        ["how", "many" | "heavy" | "high" | "tall" | "wide" | "far" | "old" | "big", ..] => {
            has_number
        }
        ["how", "long" | "soon", ..] => period && has_number,
        ["when", ..] | ["what" | "which", "day" | "date" | "month" | "time" | "night", ..] => {
            timed || has_number
        }
        _ => return (false, false),
    };
    (expected, !expected)
}

fn qualifier(word: &str) -> bool {
    member(
        word,
        concat!(
            "after before instead unless without except only not never other outside during ",
            "next first second last third early late different extra another east west north south"
        ),
    )
}

// Opposite directions and changes of sign often get *higher* retrieval
// scores than true paraphrases. Suppress recommendations on explicit clashes.
fn clash(q: &[&str], a: &[&str]) -> bool {
    let has = |list: &[&str], set: &str| list.iter().any(|w| member(w, set));
    // A change of plan states the new location or time. Do not infer
    // the original arrangement unless the quote identifies it.
    let original = "original originally previous previously former formerly";
    if has(q, original)
        && !has(a, original)
        && has(
            a,
            "moved relocated changed switched shifted rescheduled postponed now",
        )
    {
        return true;
    }
    // Tokens shared across the two directions of an exchange are
    // strong retrieval cues but do not identify the same transaction.
    let returning = |words: &[&str]| {
        has(words, "return returns returning returned")
            || words.windows(2).any(|pair| {
                matches!(
                    pair,
                    ["hand" | "hands" | "handing", "in"] | ["give" | "bring" | "take", "back"]
                )
            })
    };
    let issuing = |words: &[&str]| has(words, "issue issues issued issuing dispense dispenses");
    if returning(q) && issuing(a) && !returning(a) || issuing(q) && returning(a) && !issuing(a) {
        return true;
    }
    // Substituting another day, meal or season can leave all other
    // content words identical. Require the named scope to survive.
    for peers in [
        "breakfast lunch brunch dinner supper",
        "spring summer autumn winter",
        "monday tuesday wednesday thursday friday saturday sunday",
    ] {
        if has(a, peers) && q.iter().any(|w| member(w, peers) && !a.contains(w)) {
            return true;
        }
    }
    // A repeated action can dominate the score even though its whole
    // object is different. Keep the passage visible for manual review.
    if let [.., "the" | "my" | "our", modifier, head] = q {
        let absent = |word: &str| !function_word(word) && !a.iter().any(|v| key(v) == key(word));
        if absent(modifier) && absent(head) {
            return true;
        }
    }
    [
        ("full filled", "empty emptied"),
        (
            "open opens opening reopen reopens reopening",
            "close closes closing shut shuts",
        ),
        ("start starts begin begins", "end ends finish finishes"),
        ("leave leaves depart departs", "arrive arrives"),
        ("below under less", "above over more"),
        ("before", "after"),
        ("with", "without"),
        ("west western westbound", "east eastern eastbound"),
        ("north northern northbound", "south southern southbound"),
        ("morning", "evening"),
        ("weekday weekdays", "weekend weekends"),
        ("adult adults", "child children"),
        ("small", "large"),
        ("temporary", "permanent"),
        ("early", "late"),
        ("inside", "outside"),
        ("increase increases", "decrease decreases"),
        ("minimum", "maximum"),
        ("buy buys", "sell sells"),
    ]
    .iter()
    .any(|(left, right)| {
        let conflict = |a1: &str, a2: &str| has(q, a1) && has(a, a2) && !has(a, a1);
        conflict(left, right) || conflict(right, left)
    })
}

fn unclear(quote: &str) -> bool {
    [
        "unknown",
        "unavailable",
        "not available",
        "not stated",
        "not specified",
        "unconfirmed",
        "to be confirmed",
        "undecided",
        "not yet",
        "under review",
        "not listed",
        "pending",
        "to be determined",
        "under discussion",
        "not provided",
        "see page",
        "see section",
    ]
    .iter()
    .any(|s| quote.contains(s))
        || quote.split_whitespace().any(|word| {
            let word = word.trim_matches(['.', ',', ';', '!']);
            // Ambiguous OCR within a number or a time. Never try to fix it.
            word.chars().any(|c| c.is_ascii_digit())
                && word.contains(['o', 'l', 'i'])
                && word
                    .chars()
                    .all(|c| c.is_ascii_digit() || "oli:-.,£$€".contains(c))
        })
}

pub(super) const WIDTH: usize = 21;
pub(super) const MAX_PROBES: usize = 6;

// Delete one unmatched content term at a time. If relevance jumps when a
// detail disappears, the quote may be about the wrong case. Use the original
// byte boundaries, even when lowercasing changes a word's byte length.
pub(super) fn probes(question: &str, quote: &str) -> Vec<String> {
    if question.len() > 2048 || quote.len() > 2048 {
        return Vec::new();
    }
    let answer = quote.to_lowercase();
    let terms = words(&answer);
    let mut start = 0;
    let mut probes = Vec::new();
    for token in words(question) {
        let Some(offset) = question[start..].find(token) else {
            break;
        };
        let at = start + offset;
        start = at + token.len();
        let word = token.to_lowercase();
        if !function_word(&word) && !terms.contains(&word.as_str()) {
            probes.push(format!("{}{}", &question[..at], &question[start..]));
            if probes.len() == MAX_PROBES {
                break;
            }
        }
    }
    probes
}

pub(super) fn extract(
    question: &str,
    quote: &str,
    winner: Score,
    others: &[Score],
    probe_logits: &[f64],
) -> Option<([f64; WIDTH], bool)> {
    if question.len() > 2048 || quote.len() > 2048 || question.is_empty() || quote.is_empty() {
        return None;
    }
    let question = question.to_lowercase();
    let quote = quote.to_lowercase();
    let q = words(&question);
    let a = words(&quote);
    let q_terms = q
        .iter()
        .copied()
        .filter(|w| !function_word(w))
        .collect::<Vec<_>>();
    if q_terms.is_empty() || a.is_empty() || !member(q[0], "what who when where why which how if could can is does do are must will should i my please") {return None;}
    let alternatives = others.iter().map(|s| s.passage).reduce(f64::max);
    let rival = others.iter().map(|s| s.sentence).reduce(f64::max);
    let second = others.iter().map(|s| s.similarity).reduce(f64::max);
    let unmatched = q_terms
        .iter()
        .copied()
        .filter(|w| !a.iter().any(|v| key(w) == key(v)))
        .collect::<Vec<_>>();
    let count = unmatched.len() as f64;
    let (compatible, missing) = expectations(&q, &a, &quote);
    let b = |x: bool| f64::from(x);
    let numeric = a.iter().any(|w| number(w) && !q.contains(w));
    let ambiguous = unclear(&quote);
    let wh = member(q[0], "what which when where who why how");
    // A plausible place alone is weak evidence if no subject or action
    // from the question survives. For a list of choices, instructions for
    // selecting one are not a list of the available alternatives.
    let anchored = q_terms.iter().any(|w| {
        w.len() > 2
            && a.iter().any(|v| {
                key(w) == key(v)
                    || v.strip_suffix("es") == Some(*w)
                    || w.strip_suffix("es") == Some(*v)
            })
    });
    let asks_for_options = member(q[0], "which what")
        && q.windows(2)
            .any(|pair| matches!(pair, ["choose" | "pick" | "select", "from"]));
    let allowed = wh
        && (q[0] != "where" || anchored)
        && (!asks_for_options || a.iter().any(|w| member(w, "and or either including")))
        && !ambiguous
        && !clash(&q, &a)
        && (q[0] != "why"
            || ["because", "due to", "since", "caus", "to avoid", "in order"]
                .iter()
                .any(|s| quote.contains(s)));
    let gains = probe_logits.iter().map(|s| (*s - winner.sentence) / 3.);
    let maximum = gains.clone().reduce(f64::max).unwrap_or(0.);
    let minimum = gains.reduce(f64::min).unwrap_or(0.);
    Some((
        [
            winner.passage / 10.,
            winner.sentence / 10.,
            winner.similarity,
            (winner.passage - alternatives.unwrap_or(winner.passage)) / 20.,
            (winner.sentence - rival.unwrap_or(winner.sentence)) / 20.,
            winner.similarity - second.unwrap_or(winner.similarity),
            ((winner.sentence - winner.passage) / 5.).clamp(-1., 1.),
            b(compatible),
            b(missing),
            b(numeric),
            b(ambiguous),
            b(unmatched.iter().any(|w| number(w) || schedule(w))),
            b(unmatched.iter().any(|w| qualifier(w))),
            b(count == 0.),
            count / q_terms.len() as f64,
            (count / 4.).min(1.),
            b(wh),
            b(q[0] == "where"
                && a.iter().any(|w| {
                    member(
                        w,
                        "at in to on by beside through from near outside under behind",
                    )
                })),
            maximum.clamp(-1., 1.),
            minimum.clamp(-1., 1.),
            maximum.clamp(0., 1.),
        ],
        allowed,
    ))
}
