//! Match a missing agent in a simple transitive clause. Compare the whole
//! object (including qualifiers) and bind the agent on the right side of
//! "by" in the passive. Keep permissions separate from actual duties.
use super::super::lexicon::singular;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Duty,
    Required,
    Permission,
    Past,
    Future,
}

// Base, third person, gerund and participle. Each synonym is restricted
// to the predicate position, so "checks" in a noun phrase stays intact.
pub(super) const VERBS: &[(&str, [&str; 4])] = &[
    (
        "approve",
        [
            "sign off on",
            "signs off on",
            "signing off on",
            "signed off on",
        ],
    ),
    ("approve", ["approve", "approves", "approving", "approved"]),
    (
        "approve",
        ["authorize", "authorizes", "authorizing", "authorized"],
    ),
    ("select", ["choose", "chooses", "choosing", "chosen"]),
    ("select", ["select", "selects", "selecting", "selected"]),
    ("provide", ["supply", "supplies", "supplying", "supplied"]),
    ("provide", ["provide", "provides", "providing", "provided"]),
    (
        "distribute",
        ["hand out", "hands out", "handing out", "handed out"],
    ),
    (
        "distribute",
        ["give out", "gives out", "giving out", "given out"],
    ),
    (
        "distribute",
        ["distribute", "distributes", "distributing", "distributed"],
    ),
    (
        "collect",
        ["pick up", "picks up", "picking up", "picked up"],
    ),
    (
        "collect",
        ["collect", "collects", "collecting", "collected"],
    ),
    ("record", ["log", "logs", "logging", "logged"]),
    ("record", ["record", "records", "recording", "recorded"]),
    (
        "inspect",
        ["inspect", "inspects", "inspecting", "inspected"],
    ),
    ("inspect", ["check", "checks", "checking", "checked"]),
    (
        "supervise",
        ["supervise", "supervises", "supervising", "supervised"],
    ),
    (
        "supervise",
        ["oversee", "oversees", "overseeing", "overseen"],
    ),
    (
        "organize",
        ["organize", "organizes", "organizing", "organized"],
    ),
    ("organize", ["arrange", "arranges", "arranging", "arranged"]),
    ("repair", ["fix", "fixes", "fixing", "fixed"]),
    ("repair", ["repair", "repairs", "repairing", "repaired"]),
    (
        "pay",
        [
            "cover the cost of",
            "covers the cost of",
            "covering the cost of",
            "covered the cost of",
        ],
    ),
    ("pay", ["pay for", "pays for", "paying for", "paid for"]),
    (
        "restart",
        ["restart", "restarts", "restarting", "restarted"],
    ),
    ("open", ["open", "opens", "opening", "opened"]),
    ("use", ["use", "uses", "using", "used"]),
    ("enter", ["enter", "enters", "entering", "entered"]),
    ("sign", ["sign", "signs", "signing", "signed"]),
    ("write", ["write", "writes", "writing", "written"]),
    ("prepare", ["prepare", "prepares", "preparing", "prepared"]),
    (
        "deliver",
        ["deliver", "delivers", "delivering", "delivered"],
    ),
    ("issue", ["issue", "issues", "issuing", "issued"]),
    ("manage", ["manage", "manages", "managing", "managed"]),
    ("teach", ["teach", "teaches", "teaching", "taught"]),
    ("lead", ["guide", "guides", "guiding", "guided"]),
    ("revise", ["revise", "revises", "revising", "revised"]),
    ("revise", ["update", "updates", "updating", "updated"]),
    ("setup", ["put up", "puts up", "putting up", "put up"]),
    ("setup", ["set up", "sets up", "setting up", "set up"]),
    ("repair", ["mend", "mends", "mending", "mended"]),
    ("lead", ["lead", "leads", "leading", "led"]),
    ("send", ["send", "sends", "sending", "sent"]),
    (
        "maintain",
        ["maintain", "maintains", "maintaining", "maintained"],
    ),
];

fn object(text: &str) -> String {
    let text = text
        .strip_prefix("a ")
        .or_else(|| text.strip_prefix("an "))
        .unwrap_or(text);
    text.split_whitespace()
        .filter(|w| *w != "the")
        .map(|w| match singular(w) {
            "photo" => "photograph",
            "additional" => "extra",
            "component" => "part",
            "employee" => "staff",
            "bicycle" => "bike",
            other => other,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

// Avoid treating a deadline ("by Friday"), pronoun, hypothetical or
// relative clause as an identified agent.
fn agent_words(text: &str) -> Option<Vec<&str>> {
    let text = text.strip_prefix("only ").unwrap_or(text);
    let words: Vec<_> = text.split_whitespace().collect();

    const EXCLUDED: &str = "to or by on from after before during can could should would will
        may must is are was were who when that which he she we they it you i someone somebody
        anyone everyone nobody allegedly reportedly perhaps usually sometimes also still
        probably apparently said says claims claimed believes believed thinks thought
        asks asked reports reported";
    let head = *words.last()?;
    if words.len() > 5
        || NON_AGENTS.contains(&text)
        || "day eve morning evening night week month year deadline mail post service"
            .split_whitespace()
            .any(|w| w == head)
        || words.iter().any(|w| {
            EXCLUDED.split_whitespace().any(|x| x == *w)
                || !w
                    .chars()
                    .all(|c| c.is_alphabetic() || c == '-' || c == '\'')
        })
    {
        return None;
    }
    Some(words)
}

pub(super) fn actor(text: &str, original: &str) -> bool {
    let Some(words) = agent_words(text) else {
        return false;
    };
    let Some(head) = words.last() else {
        return false;
    };
    // Role nouns cover uncapitalized agents. Names in the original quote
    // retain their capitalization. Restrict proper names to avoid treating
    // sentence-initial pronouns and deadlines as agents.
    const ROLES: &str =
        "accountant administrator adviser advisor agency agent applicant artist assistant
        association attendant auditor author baker bank board buyer captain caretaker cashier
        chair charity chef cleaner clerk client club coach colleague college committee company
        comptroller conductor contractor coordinator council courier crew curator custodian
        customer cyclist dancer department designer director dispatcher doctor donor driver
        editor electrician employee engineer facilitator foreman gardener guard guest guide
        inspector instructor judge leader librarian manager marshal mechanic member mentor
        monitor musician neighbor neighbour nurse office officer operator organiser organizer
        owner parent participant passenger performer photographer pilot planner player porter
        president principal producer provider pupil reader receptionist resident reviewer rider
        school secretary seller shop singer staff steward student superintendent supervisor
        supplier teacher team technician tenant trader trainer treasurer trustee tutor union
        university usher vendor visitor volunteer warden worker ranger architect florist diver merchant brewer porter";
    let head = singular(head);
    ROLES.split_whitespace().any(|role| role == head)
        || ((words.len() >= 2
            || original
                .split_once(", ")
                .and_then(|(_, clause)| clause.split_whitespace().next())
                .is_some_and(|w| w.to_lowercase() == text))
            && !matches!(words[0], "a" | "an" | "the")
            && original
                .split_whitespace()
                .map(|w| w.trim_end_matches(['.', '!']))
                .collect::<Vec<_>>()
                .windows(words.len())
                .any(|name| {
                    name.iter().zip(&words).all(|(token, w)| {
                        token.starts_with(char::is_uppercase) && token.to_lowercase() == *w
                    })
                })
            && !super::has_number_or_time(text, &std::collections::BTreeSet::new(), true))
}

// The source in "members can borrow X from Y" is the lender. When
// the question specifies a site it must qualify the borrower group.
fn lender(item: &str, s: &str, original: &str) -> bool {
    let Some((borrowers, loan)) = s.split_once(" can borrow ") else {
        return false;
    };
    let Some((what, source)) = loan.split_once(" from ") else {
        return false;
    };
    let item = if let Some((obj, site)) = item.split_once(" at ") {
        let Some((place, _)) = borrowers.rsplit_once(' ') else {
            return false;
        };
        if place != site {
            return false;
        }
        obj
    } else {
        item
    };
    actor(borrowers, original)
        && actor(source, original)
        && !object(item).is_empty()
        && object(item) == object(what)
}

fn active(text: &str) -> Option<(Mode, &'static str, &str)> {
    use Mode::*;
    let (mode, form, rest) = [
        ("is responsible for ", Duty, 2),
        ("are responsible for ", Duty, 2),
        ("is in charge of ", Duty, 2),
        ("are in charge of ", Duty, 2),
        ("has to ", Required, 0),
        ("have to ", Required, 0),
        ("must ", Required, 0),
        ("is required to ", Required, 0),
        ("are required to ", Required, 0),
        ("is allowed to ", Permission, 0),
        ("are allowed to ", Permission, 0),
        ("is authorized to ", Permission, 0),
        ("are authorized to ", Permission, 0),
        ("has permission to ", Permission, 0),
        ("can ", Permission, 0),
        ("will ", Future, 0),
    ]
    .into_iter()
    .find_map(|(prefix, m, f)| text.strip_prefix(prefix).map(|s| (m, f, s)))
    .unwrap_or((Duty, 1, text));
    for (verb, forms) in VERBS {
        for &index in if form == 1 {
            &[1, 0, 3][..]
        } else {
            std::slice::from_ref(&form)
        } {
            let mut prefix = forms[index];
            if index == 3 {
                prefix = match prefix {
                    "chosen" => "chose",
                    "given out" => "gave out",
                    "overseen" => "oversaw",
                    "written" => "wrote",
                    _ => prefix,
                };
            }
            if let Some(obj) = rest.strip_prefix(prefix).and_then(|r| r.strip_prefix(' ')) {
                return Some((if index == 3 { Past } else { mode }, verb, obj));
            }
        }
    }
    None
}

// Keep attributions local to actor questions. "Presented" can mean
// "hosted" for a TV programme, but not for an award or a schedule.
// Each row contains the role, present, past and passive forms.
#[rustfmt::skip]
const CREDITS: &[(&str, &str, &str, &str)] = &[
    ("author", "writes", "wrote", "written"),
    ("author", "authors", "authored", "authored"),
    ("director", "directs", "directed", "directed"),
    ("producer", "produces", "produced", "produced"),
    ("composer", "composes", "composed", "composed"),
    ("illustrator", "illustrates", "illustrated", "illustrated"),
    ("narrator", "narrates", "narrated", "narrated"),
    ("creator", "creates", "created", "created"),
    ("designer", "designs", "designed", "designed"),
    ("editor", "edits", "edited", "edited"),
    ("founder", "founds", "founded", "founded"),
    ("inventor", "invents", "invented", "invented"),
    ("conductor", "conducts", "conducted", "conducted"),
    ("host", "hosts", "hosted", "hosted"),
    ("presenter", "presents", "presented", "presented"),
    ("manager", "manages", "managed", "managed"),
    ("runner", "runs", "ran", "run"),
];

struct Credit<'a> {
    role: &'static str,
    work: &'a str,
    past: bool,
    nominal: bool,
}

impl<'a> Credit<'a> {
    fn parse(body: &'a str) -> Option<Self> {
        let (verb, tail) = body.split_once(' ')?;
        let (role, work, past, nominal) = if matches!(verb, "is" | "was") {
            if let Some((work, passive)) = tail.strip_suffix(" by").and_then(|s| s.rsplit_once(' '))
            {
                let &(role, ..) = CREDITS.iter().find(|r| r.3 == passive)?;
                (role, work, verb == "was", false)
            } else {
                let (noun, work) = tail
                    .strip_prefix("the ")
                    .unwrap_or(tail)
                    .split_once(" of ")
                    .or_else(|| {
                        tail.strip_prefix("the ")
                            .unwrap_or(tail)
                            .split_once(" for ")
                    })?;
                let &(role, ..) = CREDITS.iter().find(|r| r.0 == noun && noun != "runner")?;
                (role, work, verb == "was", true)
            }
        } else {
            let &(role, _, past, _) = CREDITS.iter().find(|r| r.1 == verb || r.2 == verb)?;
            (role, tail, verb == past, false)
        };
        (!work.is_empty()).then_some(Self {
            role,
            work,
            past,
            nominal,
        })
    }

    fn equivalent(&self, role: &str) -> bool {
        if role == self.role {
            return true;
        }
        let head = self
            .work
            .split_once(" on ")
            .map_or(self.work, |(name, _)| name)
            .split_whitespace()
            .last()
            .unwrap_or("");
        match (self.role, role) {
            ("host", "presenter") | ("presenter", "host") => matches!(
                head,
                "show" | "programme" | "program" | "podcast" | "broadcast" | "newscast"
            ),
            ("manager", "runner") | ("runner", "manager") => {
                "club team office department company shop store library centre center museum
                 association project business cafe café market bank kitchen shelter service
                 charity restaurant hotel workshop school studio gallery clinic venue programme
                 program network festival"
                    .split_whitespace()
                    .any(|w| w == head)
            }
            _ => false,
        }
    }

    // Require exact titles: singularizing "The Birds" changes the work.
    // A creator remains the author of a completed work; a former manager
    // is not necessarily the current manager.
    fn agent<'s>(&self, s: &'s str) -> Option<&'s str> {
        let immutable = matches!(
            self.role,
            "author" | "inventor" | "founder" | "composer" | "creator" | "illustrator"
        );
        let work = self.work;
        for &(role, present, past, passive) in CREDITS {
            if !self.equivalent(role) {
                continue;
            }
            for (was, copula, active) in [(false, "is", present), (true, "was", past)] {
                let tense = was == self.past;
                if tense || immutable && self.nominal && was {
                    if let Some(name) = s
                        .strip_suffix(&format!(" {active} {work}"))
                        .or_else(|| s.strip_prefix(&format!("{work} {copula} {passive} by ")))
                    {
                        return Some(name);
                    }
                }
                if role != "runner" && (tense || immutable && self.past && !was) {
                    let title = format!("the {role} of {work}");
                    if let Some(name) = s
                        .strip_suffix(&format!(" {copula} {title}"))
                        .or_else(|| s.strip_prefix(&format!("{title} {copula} ")))
                    {
                        return Some(name);
                    }
                }
            }
        }
        None
    }
}

pub(super) fn matches(q: &str, sentence: &str) -> bool {
    use Mode::*;
    let Some(body) = q.trim_end_matches('?').strip_prefix("who ") else {
        return false;
    };
    if let Some(credit) = Credit::parse(body) {
        let lower = sentence.trim_end_matches(['.', '!']).to_lowercase();
        return credit
            .agent(&lower)
            .is_some_and(|name| actor(name, sentence));
    }
    let body = body
        .replace("authorised", "authorized")
        .replace("organis", "organiz");
    let s = sentence
        .trim_end_matches(['.', '!'])
        .to_lowercase()
        .replace("authorised", "authorized")
        .replace("organis", "organiz");
    let (body, s) = if let Some((prefix, clause)) = s.split_once(", ") {
        let Some(bound) = super::slots::roles::fronted(&body, prefix) else {
            return false;
        };
        (bound, clause.to_owned())
    } else {
        (body, s)
    };
    if let Some(item) = body
        .strip_prefix("lends out ")
        .or_else(|| body.strip_prefix("lends "))
    {
        return lender(item, &s, sentence);
    }
    let Some((mode, verb, item)) = active(&body) else {
        return false;
    };
    let expected = object(item);
    if expected.is_empty() {
        return false;
    }
    if let Some((passive, agent)) = s.split_once(" by ") {
        if !actor(agent, sentence) {
            return false;
        }
        for (aux, m) in [
            (" is ", Duty),
            (" are ", Duty),
            (" must be ", Required),
            (" can be ", Permission),
            (" was ", Past),
            (" were ", Past),
            (" will be ", Future),
        ] {
            if m != mode {
                continue;
            }
            if let Some((obj, pred)) = passive.rsplit_once(aux) {
                return object(obj) == expected
                    && VERBS
                        .iter()
                        .any(|(action, forms)| *action == verb && forms[3] == pred);
            }
        }
        return false;
    }
    for (i, _) in s.match_indices(' ').take(6) {
        let Some((m, pred, obj)) = active(&s[i + 1..]) else {
            continue;
        };
        let agent = &s[..i];
        if mode != m || pred != verb || !actor(agent, sentence) {
            return false;
        }
        if object(obj) == expected {
            return true;
        }
        // "the museum's spring exhibition" may be anchored by
        // "the museum curator", never by an unrelated institution.
        if let Some((before, after)) = expected.split_once(" for ") {
            if let Some((site, event)) = after.split_once("'s ").or_else(|| after.split_once("’s "))
            {
                let exhibition = event
                    .strip_suffix(" show")
                    .filter(|_| matches!(site, "museum" | "gallery") && before == "photograph")
                    .map(|name| format!("{name} exhibition"));
                let event = exhibition.as_deref().unwrap_or(event);
                return agent
                    .strip_prefix("the ")
                    .unwrap_or(agent)
                    .rsplit_once(' ')
                    .is_some_and(|(place, _)| place == site)
                    && object(obj) == format!("{before} for {event}");
            }
        }
        return false;
    }
    false
}

#[rustfmt::skip]
const NON_AGENTS: &[&str] = &[
    "courier", "default", "request", "hand", "post", "express mail", "priority mail", "mail",
    "email", "phone", "text", "radio", "fax", "train", "bus", "car", "law",
];

// Prevent unordered keyword matching from converting explicit permission
// into a requirement (or a planned assignment into a completed action).
pub(in crate::grounding) fn incompatible(q: &str, lower: &str) -> bool {
    use Mode::*;
    let Some(body) = q.trim_end_matches('?').strip_prefix("who ") else {
        return false;
    };
    // A different work, role or tense can share all of the keywords.
    if let Some(credit) = Credit::parse(body) {
        return credit
            .agent(lower.trim_end_matches(['.', '!']))
            .is_none_or(|name| {
                agent_words(name).is_none()
                    || name.strip_prefix("the ").unwrap_or(name) == credit.role
                    || super::has_number_or_time(name, &std::collections::BTreeSet::new(), true)
            });
    }
    let Some(mode) = active(&body.replace("authorised", "authorized")).map(|(m, _, _)| m) else {
        return false;
    };
    if let Some((prefix, agent)) = lower.trim_end_matches(['.', '!']).rsplit_once(" by ") {
        if VERBS
            .iter()
            .any(|(_, forms)| prefix.ends_with(&format!(" {}", forms[3])))
            && agent_words(agent).is_none()
        {
            return true;
        }
    }
    let permission = [
        " can ",
        " may ",
        " allowed to ",
        " permitted to ",
        " permission to ",
        " authorized to ",
        " authorised to ",
    ]
    .iter()
    .any(|phrase| lower.contains(phrase));
    let required = [" must ", " has to ", " have to ", " required to "]
        .iter()
        .any(|phrase| lower.contains(phrase));
    let future = lower.contains(" will ");
    match mode {
        Required => !required,
        Permission => !permission,
        Future => !future,
        Past => future || permission || required,
        Duty => permission || future,
    }
}
