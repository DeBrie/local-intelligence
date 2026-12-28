//! Structured identifiers often occur inline, without a colon or equals sign.
//! A label alone is insufficient. Require a code-shaped token as well.
use regex::Regex;
use std::sync::LazyLock;

const ID_LABEL: &str = concat!(
    r"(?:(?:cust[o0]mer|client|member|patient|student|empl[o0]yee|staff|subscriber|applicant|participant|user|resident|",
    r"personal|citizen|identity|national|social[ _-]?insurance|government|tax(?:payer)?|insurance|policy|",
    r"hospital|membership|driver|voucher|loyalty|gift[ _-]?card|(?:patient|medical|health)[ _-]?record|health[ _-]?plan[ _-]?beneficiary|certificate|license|licence|",
    r"device|vehicle|biometric|unique|badge|personnel|payr[o0][l1i]{2}|beneficiary|health[ _-]?insurance)",
    r"[ _-]?(?:[i1l][ _-]?d(?:entifier|entification)?(?:[ _-]?(?:number|n[o0]\.?))?|n(?:[o0]\.?|umber)|code|ref(?:erence)?)|",
    r"national[ _-]?insurance|",
    r"mrn|vin|itin|tin|ein|nino|sin|ssn|tax[ _-]?ref|personalausweisnummer|steueridentifikationsnummer|",
    r"número de (?:identificación|cuenta|pasaporte|seguridad social|cliente|socio|empleado|paciente|afiliado)|identifiant (?:client|fiscal)|",
    r"numéro (?:de (?:client|compte|passeport|membre|dossier)|d['’](?:adhérent|employé|assuré))|dni|nie|nif|cpf|cnpj|aadhaar|pan[ _-]?(?:card|number)|",
    r"national[ _-]?id[ _-]?number|insurance[ _-]?number|passp[o0]rt[ _-]?(?:number|n[o0]\.?|id)|",
    r"driver['’]?s?[ _-]?licen[cs]e(?:[ _-]?(?:number|no\.?|id))?|",
    r"(?:(?:bank|customer|client|checking|savings)[ _-]?)?(?:account|routing|acct)(?:[ _-]?(?:id|no\.?|number))?|",
    r"swift(?:[ /_-]?bic)?(?:[ _-]?code)?|bic|iban|license[ _-]?plate|licence[ _-]?plate|",
    r"id[ _-]?(?:number|no\.?)|identification[ _-]?number|employee|patient|member|customer|student|staff|passp[o0]rt)"
);

static INLINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r#"(?i)\b(?:{ID_LABEL})["']?(?:\*\*)?(?:[\p{{Zs}}\t]*[:：=＝#№>,|?–—](?:\*\*)?[\p{{Zs}}\t]*(?:\|[ \t]*)?|[\p{{Zs}}\t]+(?:(?:is|of|was)[\p{{Zs}}\t]+)?)["']?(?P<value>[\p{{L}}\d][\p{{L}}\p{{M}}\d_./‐‑–-]{{2,}})"#
    ))
    .unwrap()
});

// A short modifier may separate the label from an explicit transcription.
// Do not carry a match across punctuation, line breaks or another field.
static TRANSCRIBED_ID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        concat!(
            r"(?i)\b(?:{})[ \t]+(?:(?:on|in|from)[ \t]+(?:[\p{{L}}'’-]+[ \t]+){{1,5}})?",
            r#"(?:reads?|shows?|is listed as|is printed as|has been corrected to)[ \t]+["']?"#,
            r"(?P<value>[\p{{L}}\d][\p{{L}}\p{{M}}\d_./‐‑–-]{{2,}})"
        ),
        ID_LABEL
    ))
    .unwrap()
});

// Every capture below is the sensitive value, leaving field delimiters intact.
static FORMS: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
    [
        // Common compact and segmented identifiers. Keep the context for
        // ambiguous formats such as a nine digit number.
        ("us_ssn", r"(?i)\b(?:ssn|social security(?: number)?|itin)[ \t:=#]*([0-9]{3}[- .]?[0-9]{2}[- .]?[0-9]{4})\b"),
        ("financial", r"(?i)\b(?:card|account|visa|mastercard|amex)(?: number)?[ \t]+(?:ending|ends)(?:[ \t]+(?:in|with))?[ \t:#]+(?:[x*•]+[ \t]*)?(\d{4})\b"),
        ("financial", r"(?i)\b(?:swift(?:[ /_-]?bic)?|bic)(?:[ _-]?code)?[ \t:=#]*([a-z]{6}[a-z0-9]{2}(?:[a-z0-9]{3})?)\b"),
        ("financial", r"(?i)\b(?:sort[ _-]?code|bank[ _-]?code|bsb(?: number)?)(?:[ \t]+is)?[ \t:=#|*]+(\d{2}[- ]?\d{2}[- ]?\d{2}|\d{3}-\d{3})\b"),
        ("financial", r"(?i)\b(?:expiry|exp(?:iration)?\.?|valid (?:thru|through)|expires)(?: date)?(?:[ \t]+(?:is|in|on))?[ \t:=#|*]+((?:0?[1-9]|1[0-2])[ \t]*[/\-][ \t]*(?:20)?\d{2})\b"),
        ("financial", r"(?i)\b(?:cvv2?|cvc2?|cid|(?:card )?(?:security|verification) code)(?: code)?(?:[ \t]+(?:is|was|of))?[ \t:=#]+([0-9]{3,4})\b"),
        ("financial", r"(?i)\b(?:account|acct|routing|national id|tax id|social insurance|passport|medical record|health plan beneficiary)(?:[ _-]?(?:number|no\.?|id))?(?:[ \t]+is)?[ \t:=#|*]+(\d{2,6}(?:[\p{Zs}\t‐‑–-]\d{2,6}){1,5})\b"),
        ("custom", r"\b([A-HJ-NPR-Z0-9]{13}[0-9]{4})\b"),
        ("custom", r"(?i)\b([0-9a-f]{32}|[0-9a-f]{40}|[0-9a-f]{64})\b"),
        ("custom", r"(?i)\b(?:health plan beneficiary|medical record|national id|tax id|insurance|account)(?:[ \t]+(?:number|id))?(?:[ \t]+(?:is|of))?[ \t:=#|*]+(\d{3,4} \d{3,4} (?:\d{3,4}(?: [a-z]{2})?|\d{2}))\b"),
        ("custom", r"(?i)\b(?:license|licence) plate(?: number)?(?:[ \t]+is)?[ \t:=#|*]+([a-z]{1,4} \d{3,5})\b"),
        ("custom", r"(?i)\b(?:blood[ _-]?(?:type|group))(?:[ \t]+(?:is|of|being|was(?: identified as)?))?[ \t:=#|*]+((?:ab|a|b|o)[ \t]*(?:[+−-]|positive\b|negative\b))"),
        ("custom", r"(?i)\b(?:employed (?:on (?:a )?|as (?:a |an )?)?|(?:i am|he is|she is|they are) (?:currently )?)((?:part|full)[ -]time|unemployed|self[ -]employed|retired|freelance|casual)\b"),
        ("custom", r"(?i)\b(?:(?:i|he|she|they|we) work(?:s)? as|(?:i am|he is|she is|they are) employed as|(?:i am|he is|she is) working as) (?:an? )?([\p{L}’'-]+(?: [\p{L}’'-]+){0,4})\b"),
        ("custom", r#"(?i)\b(?:employment[ _-]?status|occupation|profession|education[ _-]?level|religion|religious[ _-]?beliefs?|sexual(?:[ _-]?orientation|ity)|political[ _-]?(?:view|affiliation)s?|race|ethnicity|gender|marital[ _-]?status|(?:native|preferred|primary)[ _-]?language|mother[ _-]?tongue)\b["']?(?:\*\*)?(?:[ \t]*[:=|](?:\*\*)?[ \t]*|[ \t]+(?:is|are|was|were)[ \t]+)["']?([\p{L}\p{M}’'\-]+(?:[ \t]+[\p{L}\p{M}’'\-]+){0,4})\b"#),
        ("custom", r"(?i)\b(?:biometric (?:identifier|data)|medical record number|health plan beneficiary number|customer id|api key|routing number|cvv|cvc|pin)\b(?:[ \t,]+[\p{L}’'-]+){0,6}[ \t]+(?:is|was|as|of)[ \t]+([\w./+~-]*\d[\w./+~-]{2,})\b"),
        ("custom", r"(?i)\b(?:post[ _-]?code|zip(?:[ _-]?code)?|postal[ _-]?code)[ \t:=#|*]+(\d{4,7}(?:-\d{4})?|[a-z]{1,2}\d[a-z0-9]?[ \t]*\d[a-z]{2}|[a-z]\d[a-z][ \t]*\d[a-z]\d)\b"),
        ("password", r"(?i)\b(?:pin(?:[ _-]?code)?|otp|one[ -]?time (?:login |access |verification |security )?(?:code|passcode|password)|(?:security|verification|confirmation|login|authentication|2fa|mfa|access) code)(?:[ \t]+is)?[ \t:=#]+([0-9]{4,10})\b"),
        ("password", r"(?i)\b(?:pin(?:[ _-]?code)?|otp|passcode|verification code)(?:[ \t]+is)?[ \t:=#]+(\d(?:[\p{Zs}\t-]?\d){3,9})\b"),
        ("password", r"(?i)\b(?:door|entry|access|gate|alarm) code(?: for(?: [\p{L}’'-]+){1,5})?(?: is)?[ \t:=#]+(\d{4,10})\b"),
        ("password", r"(?i)\b(?:clave(?: temporal| de acceso)?|contraseña(?: temporal)?|código de acceso)[ \t]+es[ \t]+(\S+)"),
        // A bare "code" can also refer to products or coupons.
        ("password", r"(?i)\bcode[ \t:=#]+(\d{4,10})[ \t]+(?:to|for)[ \t]+(?:verify|verification|sign[ -]?in|log[ -]?in|authenticate|access|reset)\b"),
        ("custom", r#"(?i)\blog[ -]?in(?:[ _-]?(?:id|name))?["']?[ \t]*[:=][ \t]*["']?([\p{L}\d.-]+[_@.\d-][\w.@-]+)"#),
        // Userinfo in a connection URI can include a percent-encoded password.
        // Keep URI schemes extensible and stop at whitespace or delimiters.
        ("password", r#"(?i)\b([a-z][a-z0-9+.\-]{0,31}://[^\s/<>"]+@[^\s<>"]+)"#),
        ("custom", r"(?i)\b(?:vehicle registration|number plate|registration plate|licen[cs]e plate)(?: number)?(?: is)?[ \t:=#]+([a-z]{2}\d{2}[ \t-]?[a-z]{3}|[a-z]{1,3}[ \t-]\d{1,4}[ \t-][a-z]{1,3})\b"),
        ("custom", r"(?i)\b((?:session(?:[ _-]?(?:id|token))?|auth[ _-]?(?:cookie|token)|csrftoken|xsrf-token|phpsessid|jsessionid|connect\.sid)=[^\s;]+(?:;[ \t]*(?:path|domain|expires|max-age|samesite|httponly|secure)(?:=[^\r\n;]*)?)*)"),
        ("password", r"(?i)\bbearer[ \t]+([a-z0-9_~./+=-]{6,})"),
        ("password", r"(?i)\bauthorization[ \t]*[:=][ \t]*(?:(?:bearer|basic|api[ _-]?key|token)[ \t]+)?([^\s,;]+)"),
        ("password", r"\b((?:sk-(?:proj-)?|sk_(?:live|test)_|[A-Za-z]{2,10}_(?:live|test|secret|public|prod|sandbox)_|gh[pousr]_|github_pat_|xox[baprs]-|AKIA|ASIA|AIza)[a-zA-Z0-9_-]{16,})\b"),
        ("password", r"\b(eyJ[a-zA-Z0-9_-]+\.[a-zA-Z0-9_-]+\.[a-zA-Z0-9_-]+)\b"),
        ("password", r"(?s)(-----BEGIN (?:[A-Z0-9 ]+ )?PRIVATE KEY-----.*?(?:-----END (?:[A-Z0-9 ]+ )?PRIVATE KEY-----|\z))"),
        ("custom", r"(?i)\b(?:nin[o]?|national insurance(?: number)?)(?:[ \t]+(?:is|was))?[ \t:=#]+([a-z]{2} ?\d\d ?\d\d ?\d\d ?[a-d])\b"),
        ("custom", r"(?i)\b(?:aadhaar|aadhar)(?:[ \t]+(?:no\.?|number|id))?[ \t:=#]+(\d{4}[- ]?\d{4}[- ]?\d{4})\b"),
        ("custom", r"\b(\d{3}\.\d{3}\.\d{3}-\d{2}|\d{2}\.\d{3}\.\d{3}/\d{4}-\d{2})\b"),
        ("custom", r"(?:身份证号?码?|身分證(?:字號)?|客户编号|学号|员工编号|口座番号|顧客番号)[ \t:：=]*([\p{L}\d-]{4,})"),
        // A trunk prefix or explicit phone label distinguishes a domestic
        // sequence from prices, software versions and dates.
        ("phone_number", r"(?i)\b(0[1-9]\d{0,3}(?:[ .‐‑–-]\d{2,5}){2,4}|0[1-9]\d{2,3}[ \t‐‑–-]\d{6,7})\b"),
        ("custom", r"(?i)\b(?:ext\.?|extension|extensión|poste)[ \t]*[:=#][ \t]*(\d{2,7})\b"),
        ("phone_number", r"(?i)\b(?:ph[o0]ne|m[o0]b[i1l][l1i]e|teleph[o0]ne|tel\.?|call|fax|sms|whatsapp|téléphone|teléfono|telefon|celular|tél\.?|電話|手机|电话)(?:[ \t]+(?:number|n[o0]\.?))?[ \t:=：#]+([+＋(]?\d(?:[\p{Zs}\t().‐‑–-]*[\dOo]){6,14})\b"),
        ("email_address", r"(?i)\b([\w%+'-]+(?:\.[\w%+'-]+)*[ \t]+at[ \t]+[\w-]+(?:[ \t]+dot[ \t]+[\w-]+)+)\b"),
        ("person", concat!(
            r"\b(?i:my name is|signed by|prepared by|contact person|applicant,|booking for|reserved for|reservation for|attn|attention|à l['’]attention de|(?:le )?compte de|au nom de|titulaire du compte|entregar a|a la atención de|dear|mr\.?|ms\.?|mrs\.?|dr\.?|prof\.?)",
            r"[\p{Zs}\t:=,]+([\p{Lu}\p{Lt}][\p{L}\p{M}'’‐‑-]+(?:[\p{Zs}\t]+(?:[\p{Lu}]\.|[\p{Lu}\p{Lt}][\p{L}\p{M}'’‐‑-]+)){0,3})\b"
        )),
        // Without an assignment delimiter, require a first and a family
        // name. A single capitalized word can be a field heading or "ID".
        ("person", concat!(
            r"\b(?i:(?:tenant|applicant|patient|recipient|resident|policyholder|borrower|beneficiary)(?:[ _-]?name)?|",
            r"(?:employee|cust[o0]mer|cl[i1l]ent|student|member|subscriber)[ _-]?name|",
            r"(?:contactez|contacter|joindre|contate|contactar a|comuníquese con)|",
            r"(?:alumn[ao]|estudiante|paciente|cliente|titular|solicitante|beneficiari[ao]) (?:es|son|se llama)|",
            r"full name|emergency contact|issued to|registered to|addressed to|please ask|nom (?:complet|du client)|nombre (?:completo|del cliente)|nome completo|ansprechpartner)",
            r"[\p{Zs}\t]+([\p{Lu}\p{Lt}][\p{Ll}\p{M}'’‐‑-][\p{L}\p{M}'’‐‑-]*",
            r"(?:[\p{Zs}\t]+(?:[\p{Lu}]\.|de|del|der|van|von|da|la)){0,3}",
            r"(?:[\p{Zs}\t]+[\p{Lu}\p{Lt}][\p{Ll}\p{M}'’‐‑-][\p{L}\p{M}'’‐‑-]*){1,3})\b"
        )),
        ("address", r"(?i)\b(?:(?:home|street|mailing|residential|postal|billing|shipping|delivery|permanent)[ _-]?)?address[ \t]*[:=][ \t]*(\d{1,6}[a-z]?[ \t]+[\p{L}\p{M}0-9’'-]+(?:[ \t]+[\p{L}\p{M}0-9’'-]+){1,6}(?:,[ \t]+[\p{L}\p{M}0-9’'-]+(?:[ \t]+[\p{L}\p{M}0-9’'-]+){0,3}){0,3})"),
        ("address", r"(?i)\b(\d{1,6}[a-z]?[ ,\t]+(?:rue|avenue|boulevard|place|chemin|allée|route|calle)[ \t]+[\p{L}\p{M}'’.-]+(?:[ \t]+[\p{L}\p{M}'’.-]+){0,4})"),
        ("address", r"(?i)\b([\p{L}\p{M}-]+(?:straße|strasse|str\.|platz|weg|gasse)[ \t]+\d{1,5}[a-z]?)\b"),
    ]
    .into_iter().map(|(kind, expression)| (kind, Regex::new(expression).unwrap())).collect()
});

static EXTENSION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^[ \t,]*(?:ext(?:ension)?\.?|x)[ \t.:#]*\d{1,7}\b").unwrap());

pub(super) fn phone_end(text: &str, end: usize) -> usize {
    EXTENSION.find(&text[end..]).map_or(end, |m| end + m.end())
}

// Extend only a detected street, never a standalone business or product code.
pub(super) fn address_end(text: &str, end: usize) -> usize {
    static LOCALITY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"^[ \t]*,[ \t]+[\p{Lu}][\p{L}\p{M}'’-]+(?:[ \t]+[\p{Lu}][\p{L}\p{M}'’-]+){0,3}",
            r"(?:,?[ \t]+(?:[A-Z]{1,2}\d[A-Z0-9]?[ \t]+\d[A-Z]{2}|[A-Z]{2}[ \t]+\d{5}(?:-\d{4})?|[A-Z]\d[A-Z][ \t]+\d[A-Z]\d|\d{4,6}))?\b"
        )).unwrap()
    });
    LOCALITY.find(&text[end..]).map_or(end, |m| end + m.end())
}

// Preserve byte offsets in the original line. Delimiters at the outside
// of a row are optional. Only an odd run of backslashes escapes a pipe.
fn cells(line: &str) -> impl Iterator<Item = (usize, &str)> {
    let row = line.trim();
    let mut start = usize::from(row.starts_with('|'));
    let indent = line.len() - line.trim_start().len();
    row.match_indices('|')
        .map(|(i, _)| i)
        .filter(move |&i| row[..i].bytes().rev().take_while(|&b| b == b'\\').count() % 2 == 0)
        .chain(std::iter::once(row.len()))
        .filter_map(move |end| {
            if end < start || (end == row.len() && end == start) {
                return None;
            }
            let cell = &row[start..end];
            let from = indent + start + cell.len() - cell.trim_start().len();
            start = end + 1;
            Some((from, cell.trim()))
        })
}

// A value may be separated from its label by a Markdown header and several
// records. Treat a row as a header only when followed by a matching divider.
// Keep independent text rules running on the entire table as usual.
fn scan_tables(text: &str, emit: &mut impl FnMut(usize, usize, &'static str)) {
    static PRIVATE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(
            r"(?i)^(?:{ID_LABEL}|(?:first|last|full|employee|client|customer|patient) name|email(?: address)?|phone(?: number)?|mobile|street address|date of birth|dob|occupation|employment status|biometric data|blood type|username|password|pin|cvv|cvc|card number|api key|ssn)$"
        )).unwrap()
    });
    let mut lines = text.split_inclusive('\n').peekable();
    let mut active = Vec::new();
    let mut offset = 0;
    while let Some(line) = lines.next() {
        let start = offset;
        offset += line.len();
        if !line.contains('|') {
            active.clear();
            continue;
        }
        if lines.peek().is_some_and(|divider| {
            divider.contains("---")
                && cells(divider).count() == cells(line).count()
                && cells(divider).all(|(_, cell)| {
                    let rule = cell.trim_matches(':');
                    rule.len() >= 3 && rule.bytes().all(|c| c == b'-')
                })
        }) {
            active.clear();
            active.extend(
                cells(line).map(|(_, label)| {
                    PRIVATE.is_match(label.trim_matches('*').trim_end_matches(':'))
                }),
            );
            offset += lines.next().unwrap().len();
            continue;
        }
        for ((pos, value), &private) in cells(line).zip(&active) {
            if private && !value.is_empty() {
                emit(start + pos, start + pos + value.len(), "custom");
            }
        }
    }
}

// In running prose the delimiter can be omitted, e.g. "use access
// token ...". Require a credential-shaped value or a direct assignment.
// The normal field rules still handle quoted values and whole-line secrets.
fn credentials(text: &str, emit: &mut impl FnMut(usize, usize, &'static str)) {
    static INLINE_SECRET: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
        r"(?i)\b(?:passw[o0]rd|pass[ _-]?code|passphrase|passwd|",
        r"(?:backup|recovery|rescue)[ _-]?(?:key|code)|",
        r"(?:api|client|application|app|private|secret|service|signing)[ _-]?(?:secret|key|token)|",
        r"(?:access|bearer|auth|refresh|session|security)[ _-]?token)",
        r#"[ \t]+(?P<assignment>(?:to|is|was)[ \t]+)?(?P<value>"[^"\r\n]+"|'[^'\r\n]+'|\S+)"#
    )).unwrap()
    });
    for item in INLINE_SECRET.captures_iter(text) {
        let matched = item.name("value").unwrap();
        let value = matched.as_str();
        let quoted = value.len() >= 2
            && value.starts_with(['"', '\''])
            && value.as_bytes().first() == value.as_bytes().last();
        let has_digit = value.bytes().any(|c| c.is_ascii_digit());
        let mixed = value.bytes().any(|c| c.is_ascii_uppercase())
            && value.bytes().any(|c| c.is_ascii_lowercase());
        let symbol = value.contains(['_', '-', '+', '%', '#', '/', '=', '@', '!', '$']);
        if quoted
            || (value.len() >= 6 && (has_digit || (mixed && symbol)))
            || (mixed && value.len() >= 12 && item.name("assignment").is_some())
        {
            let trim = usize::from(quoted);
            emit(matched.start() + trim, matched.end() - trim, "password");
        }
    }
}

pub(super) fn scan(text: &str, mut emit: impl FnMut(usize, usize, &'static str)) {
    credentials(text, &mut emit);
    if text.contains('|') && text.contains("---") {
        scan_tables(text, &mut emit);
    }
    for captures in INLINE
        .captures_iter(text)
        .chain(TRANSCRIBED_ID.captures_iter(text))
    {
        let m = captures.name("value").unwrap();
        let value = m.as_str().trim_end_matches('.');
        if value.len() >= 3 && value.chars().any(char::is_numeric) {
            emit(m.start(), m.start() + value.len(), "custom");
        }
    }
    for (kind, rule) in FORMS.iter() {
        for captures in rule.captures_iter(text) {
            let m = captures.get(1).unwrap();
            let end = if *kind == "phone_number" {
                let count = m.as_str().chars().filter(|c| c.is_numeric()).count();
                if !(7..=15).contains(&count)
                    || (count < 9 && m.start() == captures.get(0).unwrap().start())
                {
                    continue;
                }
                phone_end(text, m.end())
            } else if *kind == "address" {
                address_end(text, m.end())
            } else {
                m.end()
            };
            emit(m.start(), end, kind);
        }
    }
}

#[cfg(test)]
mod table_tests {
    #[test]
    fn escaped_pipes_and_ragged_rows_do_not_shift_or_reset_private_columns() {
        let text = "| Note | PIN | Price |\r\n:---|:---:|---:\r\n\
                    | 🎫 A \\| B | 4821 | £6 |\n\
                    C | 5937\n| D | 1145 | £2 | extra |\n\
                    E | 2083 | £4\n\nF | 2029 | £3";
        let mut covered = vec![];
        super::scan_tables(text, &mut |a, b, _| covered.push(&text[a..b]));
        assert_eq!(covered, ["4821", "5937", "1145", "2083"]);
    }
}

#[cfg(test)]
mod record_tests {
    #[test]
    fn spoken_labels_keep_identifier_boundaries() {
        for (input, sensitive) in [
            ("The hospital number is HX-204B.", "HX-204B"),
            (
                "The customer ID in the registration file reads AB-1985.",
                "AB-1985",
            ),
            ("My membership number is listed as X9028.", "X9028"),
            (
                "Use backup code X8R7-AK2J-AC99 before noon",
                "X8R7-AK2J-AC99",
            ),
            ("Contacter Anne Lenoir pour la livraison.", "Anne Lenoir"),
            ("La paciente se llama Marta Sáez.", "Marta Sáez"),
            (
                "My national insurance number is ZX 24 18 79 A.",
                "ZX 24 18 79 A",
            ),
            (
                "Un virement au nom de Rémi Brouillard, prévu jeudi.",
                "Rémi Brouillard",
            ),
            ("Refund to card ending in 8341, order 9231.", "8341"),
        ] {
            let mut found = false;
            super::scan(input, &mut |a, b, _| found |= &input[a..b] == sensitive);
            assert!(found, "{input}");
        }
    }
}

#[cfg(test)]
mod credential_tests {
    use super::*;

    #[test]
    fn inline_and_uri_secrets_are_not_limited_to_assignment_syntax() {
        for (text, secret) in [
            (
                "Set the app secret to xyZ+980f/ma before noon",
                "xyZ+980f/ma",
            ),
            ("Use session token g_345Wd7!x for the request", "g_345Wd7!x"),
            ("Wi-Fi password xPW!17.%name and device 4", "xPW!17.%name"),
            (
                "Use redis://bot:local%21@cache.invalid:6379/0 now",
                "redis://bot:local%21@cache.invalid:6379/0",
            ),
            ("The vehicle registration is AB49 RQP today", "AB49 RQP"),
            ("The membership number is MK-3471", "MK-3471"),
            ("Use driver ID QZ-5543 and a badge", "QZ-5543"),
            ("The voucher number is SD-82-34", "SD-82-34"),
        ] {
            let mut found = false;
            scan(text, &mut |a, b, _| found |= &text[a..b] == secret);
            assert!(found, "{text}");
        }
        for text in [
            "Password reset at noon",
            "Please use the client secret to connect.",
            "An API key is required.",
            "A voucher number must be provided.",
        ] {
            scan(text, &mut |_, _, _| panic!("unexpected mask: {text}"));
        }
    }
}
