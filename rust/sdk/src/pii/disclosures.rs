//! Explicit personal attributes in running prose. Match what someone says
//! about a person, never infer a trait from a name, location or profession.
mod health;
mod payments;
mod relationships;
mod roster;
mod work;

use regex::Regex;
use std::sync::LazyLock;

const WORD: &str = r"[\p{L}][\p{L}\p{M}'’‐‑-]*";
const NAME: &str = r"(?-i:\p{Lu}[\p{Ll}\p{M}'’‐‑-]+)";
const PERSON: &str = concat!(
    r"(?:patient|applicant|employee|client|customer|respondent|participant|",
    r"individual|claimant|policyholder|borrower|insured|victim|witness|user|",
    r"student|candidate|resident|member|mother|father|son|daughter|brother|sister|husband|wife|partner|spouse|grandmother|grandfather)"
);
const LABEL: &str = concat!(
    r"(?:employment[ _-]?status|occupation|profession|job[ _-]?title|education[ _-]?level|",
    r"level of education|religion|religious[ _-]?(?:beliefs?|affiliation)|faith|",
    r"sexual(?:[ _-]?orientation|ity)|political[ _-]?(?:view|affiliation|belief|leaning)s?|",
    r"race(?: (?:and )?ethnicity)?|ethnicity|ethnic[ _-]?background|nationality|",
    r"gender(?:[ _-]?identity)?|sex at birth|marital[ _-]?status|",
    r"(?:native|preferred|primary|first)[ _-]?language|mother[ _-]?tongue)"
);

fn subject() -> String {
    format!(r"(?:i|he|she|we|they|who|{PERSON})")
}

fn pattern(source: &str) -> Regex {
    Regex::new(&format!(r"(?i)\b{source}")).unwrap()
}

// An assignment or a personal assertion can introduce an open-ended value.
// Keep the prefix separate so a second disclosure in the same sentence can
// still match when the first value ends early.
static ASSIGNMENTS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    let owner = format!(r"(?:my|our|your|his|her|their|whose|{PERSON}['’]s|{NAME}['’]s)");
    let subject = subject();
    let assertion = concat!(
        r"(?:employment status|education level|occupation|job title|profession|",
        r"political (?:views?|affiliation)|religious beliefs?|sexual orientation|",
        r"marital status|gender identity|(?:preferred|first|primary|native) language|mother tongue)"
    );
    vec![
        pattern(&format!(
            r#"{LABEL}\b["']?(?:\*\*)?[ \t]*[:：=|](?:\*\*)?[ \t]*["']?"#
        )),
        pattern(&format!(
            r"(?:{owner} (?:current )?{LABEL}(?:, which)? (?:is|are|was|were|as|of)|{assertion} (?:is|are|was|were)) (?:(?:recorded|listed|noted) as )?(?:an? )?"
        )),
        pattern(&format!(
            r"{subject} (?:currently )?(?:work(?:s|ed)?|serve[sd]?) as (?:an? )?"
        )),
        pattern(&format!(
            r"{subject} (?:am|is|are|was|were) (?:currently )?(?:employed|working) as (?:an? )?"
        )),
        pattern(&format!(
            r"(?:{subject}|{NAME}) (?:self[ -])?identif(?:y|ies|ied) as (?:gender )?(?:an? )?"
        )),
    ]
});

fn assignments(text: &str, emit: &mut impl FnMut(usize, usize, &'static str)) {
    static VALUE: LazyLock<Regex> = LazyLock::new(|| {
        pattern(&format!(
            r"^(?:(?P<phrase>spiritual but not religious|research and development {ROLE})|{WORD}(?:[ \t]+{WORD}){{0,7}})\b"
        ))
    });
    static STOP: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i)[ \t]+(?:and|but|who|which|with|without|on|at|since|until|while|for|by|to|from|",
            r"in|where|when|that|as|is|was|has|have|had|will|would|can|based|working|",
            r"living|during|because|before|after|currently|now|here|there|please)\b"
        ))
        .unwrap()
    });
    static NON_VALUE: LazyLock<Regex> = LazyLock::new(|| {
        pattern(concat!(
            r"^(?:not|no|required|optional|missing|needed|unknown|unspecified|unavailable|",
            r"unset|expected|usual|important|a|an|the|well|follows|one|such|dependent|private|",
            r"and|in|for|as|with|to|at|of|subject to|based on|requested|when|now|still|",
            r"confidential|irrelevant|part of|shown|described|defined|sensitive|protected)\b"
        ))
    });
    for rule in ASSIGNMENTS.iter() {
        for cue in rule.find_iter(text) {
            let Some(found) = VALUE.captures(&text[cue.end()..]) else {
                continue;
            };
            let raw = &found[0];
            let value = if found.name("phrase").is_some() {
                raw
            } else {
                STOP.find(raw).map_or(raw, |stop| &raw[..stop.start()])
            };
            if value.is_empty() || NON_VALUE.is_match(value) {
                continue;
            }
            emit(cue.end(), cue.end() + value.len(), "custom");
        }
    }
}

const ROLE: &str = concat!(
    r"(?:engineer|manager|assistant|worker|officer|analyst|consultant|",
    r"technician|specialist|administrator|coordinator|developer|designer|",
    r"scientist|architect|accountant|mechanic|teacher|instructor|professor|",
    r"nurse|doctor|physician|surgeon|therapist|carer|lawyer|attorney|",
    r"driver|electrician|plumber|chef|cashier|clerk|receptionist|",
    r"director|supervisor|salesperson|contractor|freelancer|student|",
    r"aide|trainer|advisor|adviser|counsell?or|operator|attendant|representative|",
    r"auditor|inspector|cleaner|labou?rer|agent|broker|teller|pilot|dentist|",
    r"pharmacist|hygienist|journalist|writer|artist|musician|photographer|firefighter|",
    r"librarian|researcher|translator|interpreter|farmer|baker|waiter|waitress|",
    r"paramedic|porter|concierge|housekeeper|caretaker|intern|apprentice|veterinarian|programmer|carpenter|tutor)"
);
const AGE: &str = r"(?:1[01][0-9]|12[0-5]|[1-9]?[0-9])";
const DATE: &str = concat!(
    r"(?:0?[1-9]|[12][0-9]|3[01])(?:st|nd|rd|th)? ",
    r"(?:jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|jun(?:e)?|jul(?:y)?|",
    r"aug(?:ust)?|sep(?:t(?:ember)?)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)(?: [12][0-9]{3})?"
);
const YEARS: &str = r"(?:[ ‐‑-](?:days?|weeks?|months?|years?)[ ‐‑-]old| years? of age)";

// Keep words like "first" and "eight" out of the general date/number
// recognizers. A spoken day needs a birth cue and a month. A spoken age
// needs both a person and an explicit age unit.
fn spoken_dates_and_ages(text: &str, emit: &mut impl FnMut(usize, usize, &'static str)) {
    static BIRTH: LazyLock<Regex> = LazyLock::new(|| {
        let month = r"(?:january|february|march|april|may|june|july|august|september|october|november|december)";
        let day = concat!(
            r"(?:(?:twenty[ ‐‑-])?(?:first|second|third|fourth|fifth|sixth|seventh|eighth|ninth)|",
            r"tenth|eleventh|twelfth|thirteenth|fourteenth|fifteenth|sixteenth|seventeenth|",
            r"eighteenth|nineteenth|twentieth|thirtieth|thirty[ ‐‑-]first)"
        );
        let cue = format!(
            r"(?:(?:my|his|her|your|their|whose|{PERSON}['’]s) birthday (?:is|was|falls)(?: on)? |{} (?:was|were) born (?:on )?|(?:dob|birth[ -]?date|date of birth)(?: (?:is|was)(?: on)? |[ \t]*[:=][ \t]*)|birthday[ \t]*[:=][ \t]*)",
            subject()
        );
        pattern(&format!(
            r"{cue}((?:(?:the )?{day} (?:of )?{month}|{month} (?:the )?{day})(?:,? [12][0-9]{{3}})?)\b"
        ))
    });
    static SPOKEN_AGE: LazyLock<Regex> = LazyLock::new(|| {
        let units = r"(?:one|two|three|four|five|six|seven|eight|nine)";
        let teens =
            r"(?:ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen)";
        let age = format!(
            r"(?:{units}|{teens}|(?:twenty|thirty|forty|fifty|sixty|seventy|eighty|ninety)(?:[ ‐‑-]{units})?|one hundred(?: (?:and )?(?:{units}|{teens}|twenty(?:[ ‐‑-](?:one|two|three|four|five))?))?)"
        );
        let person = format!(
            r"(?:{}|child|grandson|granddaughter|niece|nephew|you)",
            subject()
        );
        pattern(&format!(
            r"(?:{person} (?:am|is|are|was|were)|i['’]m|(?:he|she)['’]s|(?:they|we|you)['’]re) (?:now |already |nearly |almost |just )?({age}{YEARS})\b"
        ))
    });
    for (rule, kind) in [(&*BIRTH, "date_time"), (&*SPOKEN_AGE, "custom")] {
        for found in rule.captures_iter(text) {
            let value = found.get(1).unwrap();
            emit(value.start(), value.end(), kind);
        }
    }
}

const STATUS: &str = concat!(
    r"(?:self[ ‐‑-]employed|unemployed|retired|furloughed|laid off|",
    r"(?:fully |partially )?employed|(?:working )?(?:part|full)[ ‐‑-]time|",
    r"on (?:sabbatical|(?:maternity |paternity |parental |disability |sick )?leave))"
);
const GENDER: &str = r"(?:female|male|non[ ‐‑-]?binary|transgender|cisgender|agender|genderfluid|genderqueer|intersex)";
const ORIENTATION: &str =
    r"(?:gay|lesbian|bisexual|asexual|demisexual|pansexual|queer|heterosexual|homosexual|straight)";
const FAITH: &str = concat!(
    r"(?:spiritual but not religious|non[ -]?religious|atheist|agnostic|",
    r"(?:roman )?catholic(?:ism)?|(?:orthodox )?christian(?:ity)?|",
    r"protestant|evangelical|baptist|methodist|lutheran(?:ism)?|",
    r"(?:sunni |shia )?muslim|islam|jewish|judaism|buddhis[mt]|",
    r"hindu(?:ism)?|sikh(?:ism)?|jain(?:ism)?|bah[aá]['’]?[ií])"
);
const POLITICS: &str = r"(?:(?:social )?democrat|republican|(?:democratic )?socialist|libertarian|left[ -]wing|right[ -]wing)";

// In a biography, several attributes may share a single subject or appear
// in apposition. Require a known value here, and keep each span independent.
static DESCRIPTION: LazyLock<Regex> = LazyLock::new(|| {
    let subject = subject();
    let copula = format!(
        r"{subject} (?:am|is|was|are|were|has been|have been)|i['’]m|(?:he|she)['’]s|(?:they|we)['’]re|{NAME} (?:is|was|has been)"
    );
    let apposition = format!(r"(?P<apposition>(?:{NAME}|{PERSON}),)|(?P<as>as)");
    pattern(&format!(
        r"(?:{copula}|{apposition}|{NAME} (?:works?|worked) as) (?:currently |recently |now )?(?P<article>an? )?"
    ))
});

fn descriptions(text: &str, emit: &mut impl FnMut(usize, usize, &'static str)) {
    static AGE_VALUE: LazyLock<Regex> = LazyLock::new(|| {
        pattern(&format!(
            r"^(?:actually |already |nearly |almost |just )?({AGE}{YEARS})\b"
        ))
    });
    static ATTRIBUTE: LazyLock<Regex> = LazyLock::new(|| {
        pattern(&format!(
            r"^({STATUS}|{GENDER}|{ORIENTATION}|{FAITH}|{POLITICS}|white|black|asian|african american|hispanic|latino|latina|mixed[ -]race|widowed|divorced|married|single)\b"
        ))
    });
    static BOUNDARY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(r"(?i)^(?:$|[,.;:!?\r\n)]| (?:and|but|who|with|of|since|at|from|for|by|{PERSON}|{GENDER}|{ORIENTATION}|{ROLE}|woman|man|person|voter|supporter|citizen)\b)")).unwrap()
    });
    static ROLE_VALUE: LazyLock<Regex> =
        LazyLock::new(|| pattern(&format!(r"^(?:{WORD}[ \t]+){{0,5}}{ROLE}\b")));
    static BREAK: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r"(?:in|of|for|with|from|on|at|the|a|an|my|his|her|your|their|and|who|to|as|is|was|by|like|our|than)\b",
        )
    });
    static IMPERSONAL: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r"^(?:this|that|it|what|there|here|these|those|which|each|one|color|colour|background)\b",
        )
    });
    static INVERTED: LazyLock<Regex> = LazyLock::new(|| {
        pattern(&format!(
            r"^(?:{WORD} ){{0,5}}{WORD}, (?:i|he|she|we|they|{NAME})\b"
        ))
    });
    for found in DESCRIPTION.captures_iter(text) {
        let cue = found.get(0).unwrap();
        let mut pos = cue.end();
        let mut article = found.name("article").is_some();
        if IMPERSONAL.is_match(cue.as_str())
            || (found.name("as").is_some() && !(article && INVERTED.is_match(&text[pos..])))
            || (found.name("apposition").is_some() && !article)
        {
            continue;
        }
        if let Some(age) = AGE_VALUE.captures(&text[pos..]) {
            let value = age.get(1).unwrap();
            emit(pos + value.start(), pos + value.end(), "custom");
            pos += age[0].len();
            if !text[pos..].starts_with(' ') {
                continue;
            }
            pos += 1;
        }
        while let Some(value) = ATTRIBUTE.find(&text[pos..]) {
            let end = pos + value.len();
            if !BOUNDARY.is_match(&text[end..]) {
                break;
            }
            emit(pos, end, "custom");
            pos = end;
            if !text[pos..].starts_with(' ') {
                break;
            }
            pos += 1;
            if text[pos..].starts_with("and ") {
                pos += 4;
                article = false;
            }
        }
        if article {
            if let Some(title) = ROLE_VALUE.find(&text[pos..]) {
                if !BREAK.is_match(title.as_str()) && BOUNDARY.is_match(&text[pos + title.len()..])
                {
                    emit(pos, pos + title.len(), "custom");
                }
            }
        }
    }
}

static PROSE: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    let subject = format!(r"(?:{}|{NAME})", subject());
    let degree = concat!(
        r"(?:high school diploma|some college|graduate (?:level|degree)|",
        r"(?:associate|bachelor|master)(?:['’]s(?: degree)?|s? degree)|",
        r"doctorate|ph\.?d|doctoral degree|vocational certificate)"
    );
    let hours = r"(?:part[ ‐‑-]time|full[ ‐‑-]time|freelance|casual)";
    let party = format!(r"(?:{NAME} ){{1,4}}party");
    let grade = r"(?:100|[0-9]{1,2})(?:\.[0-9]+)?(?:%| per ?cent| out of 100|/100)";
    let residency = r"(?:(?:pre[ -]?)?settled status|permanent residen(?:cy|ce)|(?:indefinite )?leave to remain|refugee status|asylum|(?:work|residence) permit|(?:student|work|family) visa)";
    vec![
        // A score alone could be a game or statistic. Require both an
        // individual and an explicit assessment, and keep the spans separate.
        pattern(&format!(
            r"{subject} (?:scored|got|received|achieved) ({grade}) (?:in|on|for) (?:my|his|her|their|the) (?:last |final |first |latest )?((?:{WORD} ){{0,3}}?(?:exam(?:ination)?|test|assessment|midterm|dissertation))\b"
        )),
        pattern(&format!(
            r"(?:my|our|his|her|their) (?:eldest |youngest |older |younger )?(?:daughter|son|child|children)(?: {NAME})? (?:is starting|starts?|started|will start|is in|is entering) (reception|kindergarten|preschool|nursery|(?:year|grade) [0-9]{{1,2}}|(?:primary|secondary|high) school)\b"
        )),
        pattern(&format!(
            r"{subject}(?: have| has|['’]ve|['’]s)? (?:just |recently )?(?:applied for|received|obtained|was granted|been granted|was denied|been denied) (?:an? )?({residency})\b"
        )),
        pattern(&format!(
            r"{subject} (?:need|needs|require|requires|requested|ordered|would like) (?:an? )?((?:kosher|halal|gluten[ -]free|nut[ -]free|dairy[ -]free|vegan|vegetarian|diabetic) (?:meal|food|menu|diet|option)s?)\b"
        )),
        pattern(&format!(
            r"{subject} (?:came out|comes? out|coming out|have come out|has come out) as (?:an? )?({GENDER}|{ORIENTATION}|bi|trans)\b"
        )),
        pattern(&format!(
            r"(?:{subject} (?:am|is|was|are|were)|i['’]m|(?:he|she)['’]s|they['’]re) (?:an? )?(?:practi[cs]ing|devout|observant|non[ -]practi[cs]ing) ({FAITH})\b"
        )),
        // Constrain "turning 18" to a person and a time or clause boundary.
        // A family member's name is already handled in identity::names.
        pattern(&format!(
            r"(?:i|he|she|they|{PERSON}(?: {NAME}){{0,2}}) (?:turns?|turned|will turn|(?:am|is|are) turning) ({AGE})\b(?:[.,;!?]|$| (?:years?|on|in|this|next|last|today|tomorrow|yesterday|soon|and|but)\b)"
        )),
        pattern(&format!(
            r"(?:my|his|her|your|their|whose|{PERSON}['’]s|{NAME}['’]s) age(?:, which)?(?: is| was| of| as)?[ :=]+({AGE})\b"
        )),
        pattern(&format!(
            r"(?:age[ \t]*[:=][ \t]*|(?:{PERSON}|{NAME}|{GENDER}), aged? |{subject} (?:is|was) (?:currently )?aged? )({AGE})\b"
        )),
        pattern(&format!(
            r"(?:{subject} |and )(?:graduated from|finished|completed) (high school)\b"
        )),
        pattern(&format!(
            r"{subject} (?:has|have|had) an? (high school|graduate level) education\b"
        )),
        pattern(&format!(
            r"(?:{subject} |and )(?:hold|holds|earned|completed|have|has|obtained|received|graduated from|finished) (?:(?:an?|my|his|her|their) )?({degree})\b"
        )),
        pattern(&format!(
            r"(?:my|his|her|their|your) ((?:{degree}|degree|diploma|certificate) in {WORD}(?: {WORD}){{0,4}}?)\b(?:$|[.,;!?]| (?:count|qualify|meet|satisfy|be|is|was|has|from|at|for|to|with|but|before|after|in)\b)"
        )),
        pattern(&format!(
            r"(?:{subject} (?:works?|worked)|employed(?: (?:on|as) an?)?) ({hours})\b"
        )),
        pattern(&format!(
            r"(?:my|his|her|their|your) ({hours}) employment\b"
        )),
        pattern(&format!(
            r"(?:my|his|her|their|your) (?:current )?(?:position|role) (?:is|was) (?:an? )?((?:{WORD} ){{0,4}}?{ROLE})\b"
        )),
        pattern(&format!(r"(?:gender|sex)(?: at birth)?[ :=]+({GENDER})\b")),
        pattern(&format!(
            r"(?m)(?:^|recorded |listed |declared )(?:gender|sex|sexuality|religion|ethnicity|race) (?:is|was) ({GENDER}|{ORIENTATION}|{FAITH}|asian|white|black|hispanic|latino|latina)\b"
        )),
        pattern(&format!(
            r"(?:identifying|identified) as (?:an? )?({GENDER}|{ORIENTATION}|{FAITH}|{POLITICS})\b"
        )),
        pattern(&format!(
            r"(?:am|is|was|are|who|{PERSON}|{GENDER}|{FAITH}) of (?:the )?((?:{WORD} ){{0,2}}?{WORD}) (?:race ethnicity|ethnicity|ethnic origin|descent)\b"
        )),
        pattern(&format!(
            r"(?:{subject} |and )(?:practices?|practises?|converted to|was raised) ((?:{NAME} )?{FAITH}|{NAME} (?:traditional )?religion|church of {NAME})\b"
        )),
        pattern(&format!(
            r"{subject} (?:am|is|are|was|were) (?:registered as )?an? ({party}|{POLITICS}|progressive(?: conservative)?|independent|conservative|liberal|labour) (?:voter|supporter|member)\b"
        )),
        pattern(&format!(
            r"{subject} (?:voted for|votes? for|support(?:s)?|(?:am|is|are) a member of) (?:the )?({party}|{POLITICS}|labour)\b"
        )),
    ]
});

fn languages(text: &str, emit: &mut impl FnMut(usize, usize, &'static str)) {
    static CUE: LazyLock<Regex> = LazyLock::new(|| {
        pattern(&format!(
            r"(?:(?:i|he|she|we|they|who|and|{PERSON}|{NAME}) (?:(?:primarily |also )?(?:speaks?|spoke|grew up speaking|was raised speaking)|(?:am|is|are) (?:fluent in|a native speaker of)|prefers? to (?:speak|communicate) in)|(?:i['’]m|(?:he|she)['’]s|(?:they|we)['’]re) (?:fluent in|a native speaker of)) "
        ))
    });
    static LANGUAGE: LazyLock<Regex> = LazyLock::new(|| {
        pattern(&format!(
            r"^(?:(?:{NAME} )?sign language|bahasa {NAME}|{NAME} (?:creole|chinese|arabic)|{NAME}|english|spanish|french|arabic|mandarin|german|chinese|portuguese|italian|hindi|urdu|bengali|japanese|korean|russian|polish|dutch)\b"
        ))
    });
    static JOIN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^(?:, (?:and )?| and | / )").unwrap());
    static NON_LANGUAGE: LazyLock<Regex> = LazyLock::new(|| {
        pattern(concat!(
            r"^(?:monday|tuesday|wednesday|thursday|friday|saturday|sunday|",
            r"tomorrow|today|weekly|daily|monthly|publicly|python|rust|java|",
            r"i|we|she|he|they|it|but|and|then|please|now|next|with|to|at|on)\b"
        ))
    });
    for cue in CUE.find_iter(text) {
        let mut pos = cue.end();
        while let Some(value) = LANGUAGE.find(&text[pos..]) {
            if NON_LANGUAGE.is_match(value.as_str()) {
                break;
            }
            pos += value.len();
            emit(pos - value.len(), pos, "custom");
            let Some(join) = JOIN.find(&text[pos..]) else {
                break;
            };
            pos += join.len();
        }
    }
}

pub(super) fn scan(text: &str, mut emit: impl FnMut(usize, usize, &'static str)) {
    spoken_dates_and_ages(text, &mut emit);
    health::scan(text, &mut emit);
    payments::scan(text, &mut emit);
    relationships::scan(text, &mut emit);
    roster::scan(text, &mut emit);
    work::scan(text, &mut emit);
    assignments(text, &mut emit);
    descriptions(text, &mut emit);
    languages(text, &mut emit);
    for rule in PROSE.iter() {
        for found in rule.captures_iter(text) {
            for value in found.iter().skip(1).flatten() {
                emit(value.start(), value.end(), "custom");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn spelled_birthdays_and_ages_are_scoped_to_a_person() {
        for (text, expected, kind) in [
            (
                "🍰 My birthday is on the fifth of July and I plan to travel.",
                "the fifth of July",
                "date_time",
            ),
            (
                "The employee was born on March twenty-first, 1986.",
                "March twenty-first, 1986",
                "date_time",
            ),
            (
                "Date of birth: the thirty-first of December 1979.",
                "the thirty-first of December 1979",
                "date_time",
            ),
            (
                "His daughter is nine years old and swims here.",
                "nine years old",
                "custom",
            ),
            (
                "I'm now thirty-two years of age.",
                "thirty-two years of age",
                "custom",
            ),
            (
                "My grandmother is one hundred and three years old.",
                "one hundred and three years old",
                "custom",
            ),
        ] {
            let mut found = vec![];
            super::scan(text, |a, b, label| found.push((&text[a..b], label)));
            assert_eq!(found, [(expected, kind)], "{text}");
        }
    }

    #[test]
    fn personal_circumstances_require_a_subject() {
        for (text, expected) in [
            (
                "She achieved 76.5% on her final organic chemistry exam.",
                vec!["76.5%", "organic chemistry exam"],
            ),
            (
                "Our son Finn starts kindergarten in August.",
                vec!["kindergarten"],
            ),
            ("He was granted a work visa last year.", vec!["work visa"]),
            ("I require a halal meal on the flight.", vec!["halal meal"]),
            ("I got 75% on the public scoreboard.", vec![]),
            ("The course covers asylum and refugee status.", vec![]),
            ("The school serves vegetarian meals.", vec![]),
        ] {
            let mut found = Vec::new();
            super::scan(text, |start, end, _| found.push(&text[start..end]));
            assert_eq!(found, expected, "{text}");
        }
    }

    #[test]
    fn explicit_attributes_stop_at_clause_boundaries() {
        for (text, expected) in [
            (
                "🌿 She is a biomedical engineer at the clinic.",
                "biomedical engineer",
            ),
            ("I'm currently self-employed.", "self-employed"),
            (
                "Will her diploma in early childhood education qualify for entry?",
                "diploma in early childhood education",
            ),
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
            ("He is an observant Muslim.", "Muslim"),
            ("I’m a practicing Catholic.", "Catholic"),
            ("They came out as nonbinary to their parents.", "nonbinary"),
            ("My annual salary rose to £47,350 last week.", "£47,350"),
            ("He earns USD 83,541.50 per year.", "USD 83,541.50"),
            (
                "The employee’s net monthly pay is 2 500 euros.",
                "2 500 euros",
            ),
            ("I am paid $31.75 an hour.", "$31.75"),
            ("Her bonus was increased to €6.500,00.", "€6.500,00"),
            ("I’m fluent in Vietnamese.", "Vietnamese"),
            (
                "My occupation is research and development engineer.",
                "research and development engineer",
            ),
            ("Primary language is Icelandic.", "Icelandic"),
            ("Recorded gender is male.", "male"),
            (
                "I work as a radio astronomer at the observatory.",
                "radio astronomer",
            ),
            (
                "She is employed as a lab technician on weekdays.",
                "lab technician",
            ),
            ("As a sales manager, I often travel.", "sales manager"),
            ("Ari works as a dental assistant.", "dental assistant"),
            (
                "My job title is wildlife biologist with the park service.",
                "wildlife biologist",
            ),
            (
                "Her employment status was noted as on parental leave.",
                "on parental leave",
            ),
            (
                "Mara earned her associate degree last year.",
                "associate degree",
            ),
            ("He finished high school in June.", "high school"),
            ("My first language is Bahasa Indonesia.", "Bahasa Indonesia"),
            ("I prefer to communicate in German.", "German"),
            (
                "The client converted to Roman Catholicism.",
                "Roman Catholicism",
            ),
            ("He voted for the Green Party.", "Green Party"),
            ("I am of Sámi descent.", "Sámi"),
            ("The claimant is currently furloughed.", "furloughed"),
            ("She is straight.", "straight"),
            ("My age is 103.", "103"),
            ("His son Luka is turning 16 next week.", "16"),
            ("I turned 53 yesterday.", "53"),
            ("The patient, age 43, left early.", "43"),
            ("The employee is 51 years of age.", "51 years of age"),
            ("My daughter is 14 months old.", "14 months old"),
            ("I’m actually 39 years old today.", "39 years old"),
            (
                "Her gender identity is non-binary and she lives nearby.",
                "non-binary",
            ),
            (
                "My religious belief is spiritual but not religious.",
                "spiritual but not religious",
            ),
            (
                r#"{"political_affiliation":"Social Democrat"}"#,
                "Social Democrat",
            ),
        ] {
            let mut found = vec![];
            super::scan(text, |start, end, _| found.push(&text[start..end]));
            assert_eq!(found, [expected], "{text}");
        }
    }

    #[test]
    fn several_traits_can_share_a_subject() {
        for (text, expected) in [
            (
                "🌿 Ana, a 38-year-old female nurse, just arrived.",
                vec!["38-year-old", "female", "nurse"],
            ),
            ("They are Asian and bisexual.", vec!["Asian", "bisexual"]),
            (
                "I speak French, Arabic and American Sign Language.",
                vec!["French", "Arabic", "American Sign Language"],
            ),
            (
                "My gender is male and my occupation is park ranger.",
                vec!["male", "park ranger"],
            ),
        ] {
            let mut found = vec![];
            super::scan(text, |start, end, _| found.push(&text[start..end]));
            assert_eq!(found, expected, "{text}");
        }
    }

    #[test]
    fn ordinary_references_are_unchanged() {
        for text in [
            "The library is eight years old.",
            "The first of July is a holiday.",
            "Our birthday party is on the tenth of August.",
            "The child is eight years ahead of the class.",
            "Our company’s birthday is on the third of June.",
            "The festival was born on the first of October.",
            "My son is eight minutes late.",
            "A birthday is on the calendar for March.",
            "Her birthday is on\nthe fifth of May.",
            "Full-time positions start on Monday.",
            "The engineer will arrive at 09:00.",
            "The course is in French.",
            "Salary range for this role is £47,350 to £58,000.",
            "My annual salary rose by 4 percent.",
            "The business reported annual income of $250,000.",
            "I paid £425 for repairs.",
            "The advertised base salary is 70,000 euros.",
            "They speak weekly at the conference.",
            "We have a master key.",
            "I am a member of the book club.",
            "Call the office manager.",
            "Please identify as required.",
            "I am practising French today.",
            "The film came out as a limited edition.",
            "The race is scheduled for June. Religion is a subject in school.",
            "My gender is not relevant. My occupation is optional.",
            "We have a high school football team.",
            "I am a fan of the office manager.",
            "I am a single point of contact.",
            "He is straight ahead. She is a Christian history enthusiast.",
            "They are black boxes. This is a driver.",
            "Use this as a driver. It works as a backup.",
            "I work as usual. We serve as expected.",
            "I am a supporter of the football club.",
            "They speak Monday and she is fluent in Python.",
            "The minimum age is 18. The tower is 49 years old.",
            "The theatre is turning 80 on Tuesday.",
            "I turned 45 degrees to the left.",
            "The form asks about race and ethnicity.",
            "The committee discussed the importance of political views.",
            "The religion of the applicant is optional.",
            "The physician recommends a course of physical therapy.",
            "I am a software engineer recruiter.",
            "I am a female connector manufacturer.",
        ] {
            super::scan(text, |_, _, _| panic!("masked {text}"));
        }
    }
}
