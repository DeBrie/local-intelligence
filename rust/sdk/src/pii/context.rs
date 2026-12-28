//! Sensitive values in running text. Keep the context and the value separate:
//! only capture a matching value, with a short, bounded bridge from its cue.
use regex::Regex;
use std::sync::LazyLock;

static PATTERNS: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
    let bridge = concat!(
        r"(?:[ \t]*[,;:]?[ \t]+(?:which |that )?(?:i |we |you )?",
        r"(?:used:|use[ds]?|chose|entered|provided|assigned|received|selected|set|changed|updated|reset|",
        r"(?:(?:is|was) )?(?:listed|printed|shown|recorded|written)|ending|was|is|of|as|reads?|remains)",
        r"(?: (?:as|to|in|is|was))?|[ \t]*[:=])?[ \t,*]+"
    );
    let qualifier = r"(?: (?:for|on|to|of|associated with) (?:[\p{L}’-]+ ){0,5}[\p{L}’-]+)?";
    let pin = format!(
        r"\b(?:pin(?: code| number)?|passcode|one[ -]time (?:password|code)|security code|verification code|access code){qualifier}{bridge}(\d{{4,10}})\b"
    );
    let cvv = format!(r"\b(?:cvv2?|cvc2?|card security)(?: code)?{qualifier}{bridge}(\d{{3,4}})\b");
    let swift = format!(
        r"\b(?:swift(?:[ /_-]?bic)?|bic)(?: code)?{qualifier}{bridge}((?-i:[A-Z]{{6}})[a-z0-9]{{2}}(?:[a-z0-9]{{3}})?)\b"
    );
    let user = format!(
        r"\b(?:user[ _-]?name|login id|screen name|online handle|authenticate user|(?:log(?:s|ged|ging)?|sign(?:s|ed|ing)?)[ -]?in as){qualifier}{bridge}(@?[\w][\w.-]{{2,}})"
    );
    // A following sentence may supply the missing value. Require an
    // immediate reference back to the cue and a matching value shape.
    let followup = r"(?: again| today| just now| by (?:text|email|sms))?[.!?][ \t]+(?:it(?:['’]s| is| was| reads)|here it is|mine is)[ \t:]+";
    let insurance_cue = r"(?:nino?|national[ ‐‑-]insurance(?: number| no\.?)?)";
    let insurance_value = r"[a-z]{2}(?:[\p{Zs}\t‐‑-]?\d\d){3}[\p{Zs}\t‐‑-]?[a-d]";
    let national_insurance = format!(
        r"\b{insurance_cue}(?:(?:[^.?!;\r\n]{{0,96}}? (?:correct|actual|full|complete|replacement) (?:number|code|id)| (?:back |out |down )?(?:to (?:me|us|him|her|them) )?as)?{bridge}|{followup})({insurance_value})\b"
    );
    // A plate shape lets "registration" stand alone, without a vehicle label.
    let plate = format!(
        r"\b(?:registration(?: number| plate)?|number plate|licen[cs]e plate|(?:car|van|vehicle|truck|bike|motorcycle)(?:['’]s)? reg(?: no\.?)?){bridge}([a-z]{{2}}\d{{2}}[ \t-]?[a-z]{{3}})\b"
    );
    let otp_cue = concat!(
        r"\b(?:otp|one[ ‐‑-]?time (?:login |access |verification |security )?(?:code|password|passcode|pin)|",
        r"(?:sign[ -]?in|login|authentication|verification|security|2fa|mfa|access|reset) (?:code|pin|password))\b"
    );
    let delivery = concat!(
        r"(?: (?:that |which )?(?:i|we|you|they|he|she) (?:just |recently )?(?:got|received|requested|(?:sent|texted|emailed|issued|gave|messaged)(?: me| us| you)?)",
        r"(?: (?:by|via|in|over) (?:a |an )?(?:text|sms|email|message))?)?"
    );
    let otp = format!(
        r"{otp_cue}{delivery}(?:(?: is| was| reads)?[ \t:=]+|{followup})(\d{{3}}[ ‐‑-]\d{{3}}|\d{{4,10}})\b"
    );
    let keypad = concat!(
        r"\b(?:punch(?:ed|ing)?|typ(?:e|ed|ing)|enter(?:ed|ing)?|key(?:ed|ing)?|us(?:e|ed|ing))",
        r"(?: in)? (\d{4,10}) (?:on|in|into|at) (?:the |our |your |my |a )?",
        r"(?:door |entry |alarm |gate |security )?(?:key[ -]?pad|lock[ -]?box|key safe|combination lock)\b"
    );
    // Reference numbers also identify publications and parts. Only consider
    // them here when a booking or a journey is mentioned in the same clause.
    let booking = concat!(
        r"\b(?:(?:bookings?|reservations?|flights?|airline|hotel|tickets?|itinerary|journey|trip)",
        r"(?:(?: [\p{L}’'-]+){0,8}? (?:under|with|using))? (?:ref(?:erence)?|confirmation|locator)|",
        r"passenger name record|pnr|record locator)(?: number| code| no\.?)?",
        r"(?: is| was| of)?[ \t:=#]+([a-z0-9][a-z0-9-]{3,}[a-z0-9])\b"
    );
    // Courier references can be printed in groups. Constrain alphabetic
    // groups after a space so the next word of a sentence stays public.
    let shipment = concat!(
        r"\b(?:tracking|consignment|(?:air[ -]?)?waybill|parcel|shipment|delivery)",
        r"(?:[ _-]?(?:number|no\.?|id|code|ref(?:erence)?))",
        r"(?: is| was| reads| of)?[ \t:=#]+",
        r"([a-z0-9]+(?:[‐‑_/-][a-z0-9]+)*",
        r"(?:[\p{Zs}\t]+[a-z0-9]*[0-9][a-z0-9]*)*",
        r"(?:[\p{Zs}\t]+(?-i:[A-Z]{2}))?)\b"
    );
    let policy = concat!(
        r"\b(?:insurance policy|insurance certificate|insurance claim|policyholder id)",
        r"(?: number| no\.?| id| ref(?:erence)?)?(?: is| was| of)?[ \t:=#]+",
        r"([a-z0-9][a-z0-9_./-]{3,}[a-z0-9])\b"
    );
    let password = format!(
        r#"\b(?:password|passphrase|api key|access token|secret key|temporary code){qualifier}{delivery}{bridge}([^\s"‘’“”]+)"#
    );
    let cookie = concat!(
        r"\b([a-z][\w.-]*=[^;\s]+(?:;[ \t]*(?:",
        r"expires=[a-z]{3},? [\d -]+[a-z]{3}[- ]\d{4} [\d:]+ gmt|",
        r"(?:path|domain|max-age|samesite)=[^;\s]+|secure\b|httponly\b|partitioned\b))+)"
    );
    let calendar = r"(?:\d{4}[-/]\d\d[-/]\d\d|\d\d[-./]\d\d[-./]\d{4})";
    let clock = r"(?:[01]?\d|2[0-3])[:h][0-5]\d(?::[0-5]\d(?:\.\d+)?)?(?:[ \t]?[ap]\.?m\.?)?";
    let timestamp = format!(
        r"\b({calendar}(?:t| at | ){clock}(?:z|[-+]\d\d:\d\d| (?:gmt|utc|[ecmp][ds]t))?)(?:$|[^\w])"
    );
    let personal_date = format!(
        r"\b(?:passed away|died|admitted|diagnosed|discharged|born|treated|last seen|hospitali[sz]ed|registered|arrested)(?: [\p{{L}}-]+){{0,5}} (?:on |as of )?({calendar})\b"
    );
    let mut rules = vec![
        // A named relative or a relative's personal details disclose the
        // relationship as well as any name detected by identity::names.
        (
            "attribute",
            r"\b(?:my|his|her|their|our) (?:(?:youngest|eldest|oldest|younger|older|twin|adopted) )?((?:step)?(?:mother|father|daughter|son|brother|sister)|child|husband|wife|spouse|grandmother|grandfather|mum|mom|dad|grandson|granddaughter)\b(?:['’]s\b|,? (?-i:\p{Lu}\p{Ll}+))",
        ),
        (
            "attribute",
            r"\b(mum|mom|dad|grandma|grandpa|nan|grandad) (?:has |had |is |was )?(?:moved|moving|lives?|living|diagnosed|admitted|hospitali[sz]ed|treated|retired|passed away|died)\b",
        ),
        ("date_time", timestamp.as_str()),
        ("date_time", personal_date.as_str()),
        (
            "date_time",
            r"\b((?:mon|tue|wed|thu|fri|sat|sun),[ \t]+\d{1,2} (?:jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec) \d{4})\b",
        ),
        (
            "date_time",
            r"\b(?:timestamp|check[ -]?in time|time of (?:birth|admission|discharge|death|arrival)|time of transaction)\b(?: was| is)?[ \t:=*]+((?:[01]\d|2[0-3])[:h]?[0-5]\d(?::[0-5]\d)?)\b",
        ),
        (
            "financial",
            r"\b(?:debit|credit|payment|bank|insurance|benefit)(?:[ /-]debit)? card(?: number| no\.?)?(?: on file)?(?: is| was)?[ \t:=*]+(\d{4}(?:[ -]?\d{4}){3})\b",
        ),
        (
            "attribute",
            r"\b(?:i am|i'm|she is|he is|they are|transfusion of|donor is) ((?:ab|a|b|o)(?: (?:positive|negative)\b|[+−-] blood\b))",
        ),
        (
            "password",
            r"\b(\d{4,8}) (?:is|was) (?:your|my|the) (?:one[ -]?time |verification |login |security |access |reset )?(?:passcode|pin|code|otp|password)\b",
        ),
        ("password", pin.as_str()),
        ("password", otp.as_str()),
        ("password", keypad),
        (
            "password",
            concat!(
                r"\b(?:key[ -]?pad|lock[ -]?box|key safe|combination lock|door lock|access panel)\b",
                r"[^.!?;\r\n]{0,64}?\b(?:punch|type|enter|key|dial)(?: in)?[ \t]+(\d{4,10})\b"
            ),
        ),
        // A recovery secret often consists entirely of ordinary words.
        // For an explicit assignment consume the line or clause, including
        // the last word. Leave quoted secrets to the delimited rules below.
        (
            "phrase",
            r"\b(?:recovery|backup|secret|seed|wallet) (?:passphrase|phrase|words)(?: (?:is|was|reads|are|were)[ \t]+|[ \t]*[:=][ \t]*)([\p{L}\d][^.!?;\r\n]*)",
        ),
        // An explicit personal login can also be all lower case.
        (
            "login",
            r"\b(?:my|his|her|their|your) (?:new |old |current )?(?:user[ _-]?name|log[ -]?in id|online handle)(?: (?:for|on|at) (?:[\p{L}’-]+ ){1,5}| )(?:is|was|reads) (@?[\w][\w.-]{2,})",
        ),
        (
            "password",
            r"\b(?:one[ -]?time |verification |reset |login |security |activation )?(?:code|otp|pin) (?:sent|texted|emailed|issued|delivered) (?:directly )?(?:to|by|via|through) (?:my |our |your |the )?(?:phone|mobile|email|inbox|sms|text|app|me|you|us) (?:is|was|reads) (\d{3}[ -]\d{3}|\d{4,10})\b",
        ),
        ("custom", national_insurance.as_str()),
        ("custom", plate.as_str()),
        ("booking", booking),
        ("shipment", shipment),
        (
            "badge",
            r"\b(?:badge|(?:staff|employee|student|member|visitor|security|access) (?:card|pass)) (?:still )?(?:says|shows|displays|reads|is (?:marked|printed|labelled|labeled)(?: with)?)[ \t:#]+([\p{L}\d]+(?:[-._/][\p{L}\d]+)*)",
        ),
        ("custom", policy),
        ("financial", cvv.as_str()),
        ("financial", swift.as_str()),
        ("username", user.as_str()),
        // A messaging service alone does not identify someone's handle.
        (
            "login",
            r"\b(?:contact|reach|find|add|message|dm|ping) (?:me|him|her|them) (?:on|via) (?:signal|telegram|discord|whatsapp|skype|instagram|snapchat) (?:at|as|under) (@?[\w][\w.-]{2,})",
        ),
        ("credential", password.as_str()),
        ("cookie", cookie),
        (
            "password",
            r"\b(?:pin|passcode)\b[^.!?;\r\n]{0,30}\d{4,10} (?:and |but )?(?:has been |was |is )?(?:changed|updated|reset|replaced|switched) (?:to|by|with) (\d{4,10})\b",
        ),
        (
            "custom",
            r"\b(?:device|camera|badge|staff|patient|client|employee|subscriber|policy|member|customer|hospital|account|user|student|application|claim|registration|medical record)[ _-]?(?:no\.?|(?:with )?id|number|identified by|identifier|reference)\b(?:[ \t]+(?:assigned|provided|associated|shown|printed|on|for|with|under|to|the|my|your|his|her|their|this|file|account|card|plan|form|is|was)){0,8}[ ,:=>#*]+([\p{L}\d_-]{3,}(?:[-./][\p{L}\d_-]+)*)",
        ),
        (
            "address",
            r"\b(\d{1,5}[-/]\d{1,6}[a-z]? (?:[\p{L}\d'’-]+ ){1,4}(?:street|st|road|rd|lane|ln|avenue|ave|drive|dr|court|ct|way|place|pl|boulevard|blvd))\b",
        ),
        (
            "address",
            r"\b(\d{1,6} (?:state route|route|county road|highway|rural route|hwy) [a-z]?\d+[a-z]?)\b",
        ),
        (
            "attribute",
            r"\bblood (?:type|group)(?: (?:is|of|was|being|reported as|listed as))?[ \t:*=>]+((?:ab|a|b|o)[ \t]*(?:rh[ \t]*)?(?:positive\b|negative\b|[+−-]))",
        ),
    ];
    let phrase = concat!(
        r"\b(?:password|passphrase|api key|access token|passcode|backup code|",
        r"(?:recovery|seed|backup|secret) (?:phrase|words))\b",
        r"(?: (?:is|to|was|reads))?"
    );
    let quoted =
        [('“', '”'), ('‘', '’'), ('`', '`'), ('\'', '\''), ('"', '"')].map(|(open, close)| {
            // The closing quote of a JSON key cannot open a quoted value.
            let separator = if matches!(open, '\'' | '"') {
                r"[ \t:=]+"
            } else {
                r"[\s:=]*"
            };
            format!(r"{phrase}{separator}{open}([^{close}\r\n]{{1,320}}){close}")
        });
    rules.extend(quoted.iter().map(|s| ("password", s.as_str())));
    rules
        .into_iter()
        .map(|(kind, pattern)| (kind, Regex::new(&format!("(?i){pattern}")).unwrap()))
        .collect()
});

pub(super) fn scan(text: &str, mut emit: impl FnMut(usize, usize, &'static str)) {
    // Require both axes and plausible coordinate ranges. Include explicit
    // directions or paired parentheses that may otherwise stay visible.
    static GPS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i)(?:latitude[ \t]*[:=]?[ \t]*)?(?P<open>\()?(?P<lat>[-+]?\b\d{1,2}\.\d{3,})",
            r"(?:°?[ \t]*[ns]\b)?[ \t]*,\s*(?:longitude[ \t]*[:=]?[ \t]*)?",
            r"(?P<lon>[-+]?\d{1,3}\.\d{3,})\b(?:°?[ \t]*[ew]\b)?"
        ))
        .unwrap()
    });
    for cap in GPS.captures_iter(text) {
        let m = cap.get(0).unwrap();
        if cap["lat"].parse::<f64>().is_ok_and(|v| v.abs() <= 90.)
            && cap["lon"].parse::<f64>().is_ok_and(|v| v.abs() <= 180.)
        {
            let close = cap.name("open").is_some() && text[m.end()..].starts_with(')');
            emit(m.start(), m.end() + usize::from(close), "coordinate");
        }
    }
    for (kind, pattern) in PATTERNS.iter() {
        for capture in pattern.captures_iter(text) {
            let m = capture.get(1).unwrap();
            let value = m.as_str();
            let mut end = m.end();
            let tag = match *kind {
                "phrase" => {
                    let secret = value.trim_end();
                    if secret.split_whitespace().count() < 2
                        || secret.split_whitespace().next().is_some_and(|first| {
                            matches!(
                                first.to_ascii_lowercase().as_str(),
                                "required"
                                    | "mandatory"
                                    | "optional"
                                    | "used"
                                    | "needed"
                                    | "missing"
                                    | "never"
                                    | "not"
                                    | "important"
                            )
                        })
                    {
                        continue;
                    }
                    end = m.start() + secret.len();
                    "password"
                }
                "login" => {
                    let name = value.trim_end_matches('.');
                    if matches!(
                        name.to_ascii_lowercase().as_str(),
                        "required"
                            | "optional"
                            | "invalid"
                            | "unknown"
                            | "missing"
                            | "incorrect"
                            | "not"
                    ) {
                        continue;
                    }
                    end = m.start() + name.len();
                    "custom"
                }
                "username" => {
                    let name = value.trim_end_matches('.');
                    if !name.contains(['@', '.', '_', '-'])
                        && !name.contains(char::is_numeric)
                        && name.chars().skip(1).all(|c| !c.is_uppercase())
                    {
                        continue;
                    }
                    end = m.start() + name.len();
                    "custom"
                }
                "custom" if !value.contains(char::is_numeric) => continue,
                "badge" => {
                    if value.chars().count() < 3 || !value.contains(char::is_numeric) {
                        continue;
                    }
                    "custom"
                }
                "shipment" => {
                    if value.bytes().filter(u8::is_ascii_alphanumeric).count() < 6
                        || !value.contains(|c: char| c.is_ascii_digit())
                    {
                        continue;
                    }
                    "custom"
                }
                "booking" => {
                    let alpha_locator = value.len() == 6
                        && value.bytes().all(|b| b.is_ascii_uppercase())
                        && !matches!(value, "NUMBER" | "FORMAT" | "SAMPLE" | "PLEASE" | "NEEDED");
                    if !alpha_locator && !value.contains(char::is_numeric) {
                        continue;
                    }
                    "custom"
                }
                "address" => {
                    end = super::structured::address_end(text, end);
                    "address"
                }
                "credential" => {
                    if value.len() < 5
                        || !(value.contains(char::is_numeric)
                            || (value.chars().any(char::is_uppercase)
                                && value
                                    .contains(['@', '_', '!', '#', '$', '%', '/', '+', '=', '-'])))
                    {
                        continue;
                    }
                    "password"
                }
                "attribute" | "cookie" => "custom",
                tag => tag,
            };
            emit(m.start(), end, tag);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restrictions_and_context() {
        for (text, expected) in [
            (
                "The PIN for her new phone is 812356 and still works.",
                "812356",
            ),
            (
                "For an audit, my CVV, which was 026, is now invalid.",
                "026",
            ),
            ("My PIN was 1905 and has been changed to 5261.", "5261"),
            (
                "That account identified by SU-55010 was closed.",
                "SU-55010",
            ),
            ("The user name, Grain_Box84, was locked.", "Grain_Box84"),
            (
                "I used the passphrase “a bird felt free” last year.",
                "a bird felt free",
            ),
            ("The swift bic for the bank was AAAAFR88XYZ.", "AAAAFR88XYZ"),
            (
                "Try a_token=white; Path=/app; HttpOnly for this exercise",
                "a_token=white; Path=/app; HttpOnly",
            ),
            ("Log 📟 2027-11-03T08:11:49Z entry", "2027-11-03T08:11:49Z"),
            ("At 29.6501 N, 88.1025 W.", "29.6501 N, 88.1025 W"),
            ("At (-20.993,+22.336)", "(-20.993,+22.336)"),
            (
                "Latitude: 3.1285, Longitude: -7.2341.",
                "Latitude: 3.1285, Longitude: -7.2341",
            ),
            ("72651 is your login code.", "72651"),
            ("Our younger son Manuel is away today.", "son"),
            ("After my sister’s accident, we moved.", "sister"),
            ("Dad is living with family this year.", "Dad"),
        ] {
            let mut hits = vec![];
            scan(text, |a, b, _| hits.push(&text[a..b]));
            assert!(hits.contains(&expected), "{text}: {hits:?}");
        }
        for text in [
            "The code is required.",
            "We don't have a username yet.",
            "Our swift response was appreciated.",
            "My PIN for the card is required. Order 6632 has arrived.",
            "Release 5.002 N, 201.120 E.",
            "Choose a password for your account.",
            "Come at 16:50.",
            "The pattern x=y; z=w is valid.",
            "My mother tongue is rarely spoken in this area.",
            "The venue has a mother and child room.",
        ] {
            scan(text, |a, b, _| {
                panic!("unexpected {} in {text}", &text[a..b])
            });
        }
    }

    #[test]
    fn reported_identifiers_and_secrets_preserve_surrounding_prose() {
        for (kind, before, value, after) in [
            (
                "custom",
                "She recorded my National Insurance no. as ",
                "AB 10 09 34 D",
                " on file.",
            ),
            ("custom", "The NINO was written as ", "YZ-11-22-33-A", "."),
            (
                "custom",
                "The van's registration was ",
                "XZ17 QBC",
                " at the time.",
            ),
            (
                "password",
                "The one‑time password which I just received via SMS is ",
                "104 296",
                " for today.",
            ),
            (
                "password",
                "The verification code they requested was ",
                "780015",
                ".",
            ),
            ("password", "Try keying in ", "0528", " on the door keypad."),
            ("password", "I entered ", "809672", " into our lockbox."),
            (
                "password",
                "His seed phrase was '",
                "rain fan green road frost tea",
                "' before the change.",
            ),
            (
                "password",
                "The recovery words “",
                "alpha beta gamma delta",
                "” are private.",
            ),
            (
                "custom",
                "My ticket was filed under reference ",
                "BF5TXG",
                " on arrival.",
            ),
            ("custom", "Booking confirmation code: ", "ABCPQR", "."),
            ("custom", "His visitor badge reads ", "XE-71829", " today."),
            (
                "custom",
                "The access pass is marked with ",
                "T9.427/87",
                ".",
            ),
            (
                "custom",
                "Her student card displays ",
                "CL67130",
                " above the photo.",
            ),
            (
                "custom",
                "Check tracking number ",
                "8X662LK70083002132",
                " online.",
            ),
            ("custom", "Their shipment ID is ", "CA-4431598-Q", " today."),
            (
                "custom",
                "Parcel reference #",
                "9400 1023 0080 0084",
                " at the desk.",
            ),
            (
                "custom",
                "Waybill no. ",
                "RS 832 421 107 GB",
                " was delayed.",
            ),
            (
                "custom",
                "My insurance certificate ",
                "PC-4512/02",
                " has been updated.",
            ),
            (
                "custom",
                "Our insurance policy ",
                "HS-50125-B",
                " needs renewal.",
            ),
            ("custom", "I log in as ", "misty.sea_78", " at work."),
            ("custom", "She signs in as ", "misty428", "."),
        ] {
            let text = format!("📝 {before}{value}{after}");
            let mut hits = Vec::new();
            scan(&text, |a, b, tag| hits.push((tag, &text[a..b])));
            assert!(hits.contains(&(kind, value)), "{text}: {hits:?}");
        }
    }

    #[test]
    fn codes_require_local_personal_or_authentication_context() {
        for text in [
            "The reference T3X9M belongs to the journal article.",
            "The badge says VISITOR in block capitals.",
            "The card shows 1000 available points.",
            "Check the tracking number format on the delivery page.",
            "We are tracking 123456 packages this month.",
            "Our shipment id field is mandatory.",
            "The parcel number is 3 of 12.",
            "Flight restrictions changed. See reference AB03456.",
            "BOOKING REFERENCE NUMBER IS REQUIRED.",
            "The booking agent replied. Under reference 174983 the manual says otherwise.",
            "I sign in as administrator and read the release notes.",
            "The sign in assistant47 module is available.",
            "Visitors enter 6500 steps on the counter.",
            "A one-time payment of 240000 covers shipping.",
            "Registration was required. The item AB45 XYZ sold out.",
            "Your code was sent. Order 2353 ships next week.",
            "Insurance policy details appear on page 5001.",
            "The expression 'recovery phrase' appears in the instructions.",
            "The verification code I requested was lost. Batch 908234 was replaced.",
        ] {
            scan(text, |a, b, _| {
                panic!("unexpected {} in {text}", &text[a..b])
            });
        }
    }
}

#[cfg(test)]
mod assignment_tests {
    #[test]
    fn personal_credentials_tolerate_intervening_words() {
        for (text, value) in [
            (
                "My handle is new. My username on the site is avocet.",
                "avocet",
            ),
            ("The OTP you emailed us was 330721.", "330721"),
            ("I got the sign-in code. It’s 730 619.", "730 619"),
            ("You need a NINO? Mine is AB447788D.", "AB447788D"),
            ("My vehicle reg no is GH74 UJP.", "GH74 UJP"),
            ("I wrote the NINO down as PQ 55 22 11 B.", "PQ 55 22 11 B"),
            ("Find her via Telegram as lake.wood9 today.", "lake.wood9"),
            (
                "The access token you sent us is Blue!Ash83 and expires soon.",
                "Blue!Ash83",
            ),
            ("For the lockbox next to the gate, dial 22330.", "22330"),
            (
                "She read the National Insurance number back to him as RT 21 33 99 A.",
                "RT 21 33 99 A",
            ),
            (
                "The code delivered to my phone is 782 407 today.",
                "782 407",
            ),
            (
                "His National Insurance details changed, the correct number is QT 35 15 62 D.",
                "QT 35 15 62 D",
            ),
            (
                "My backup words are dust crane tile ash. Please store safely.",
                "dust crane tile ash",
            ),
            (
                "My seed phrase is “leaf mint plum”; put it away.",
                "leaf mint plum",
            ),
        ] {
            let mut spans = Vec::new();
            super::scan(text, |a, b, _| spans.push(&text[a..b]));
            assert!(spans.contains(&value), "{text} {spans:?}");
        }
        for text in [
            "The backup phrase is required for setup.",
            "The recovery phrase is never sent to support.",
            "The code sent to the school is confidential. 1234 is a page number.",
            "A username is required for review.",
            "Item QT 35 15 62 D sold out.",
            "Don't share a login code. Batch 751416 is defective.",
            "No one saw the OTP. Check the calendar. It's 2027.",
            "Can you find your NINO? It's 4040 on the phone menu.",
            "Use Telegram at work to view the schedule.",
            "The revised reg is GH74 UJP for foreign trade.",
            "The password you sent me is required.",
        ] {
            super::scan(text, |a, b, _| panic!("{text} unexpected {}", &text[a..b]));
        }
    }
}
