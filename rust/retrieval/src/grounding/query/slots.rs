//! Bind a missing detail to a complete assertion. Equivalent verbs apply
//! only in predicate position. The source text and citation never change.
use super::color;
use super::{actor, has_clock, has_number_or_time, is_number};
mod evidence;
mod means;
mod objects;
pub(super) mod roles;
use evidence::PLACES;
pub(super) use evidence::{detail, physical};
pub(super) use means::requires_binding;
use objects::{container, direction, instrument, location, reserved, selection, service, stored};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Field {
    Place,
    When,
    Clock,
    Frequency,
    Year,
    Day,
    Reason,
    Method,
}

fn phrase(text: &str) -> String {
    let text = text.replace('’', "'").replace('-', " ");
    let mut keys = Vec::new();
    for word in text.split_whitespace() {
        if matches!(word, "the" | "an" | "a") && keys.is_empty() {
            continue;
        }
        let word = match word {
            "backup" | "extra" => "spare",
            "check" => "inspection",
            "checks" => "inspections",
            "rainfall" => "precipitation",
            "feature" => "segment",
            "centre" => "center",
            "rota" => "roster",
            "exhibits" => "exhibitions",
            "photos" | "photo" | "photographs" => "photograph",
            "booking" | "reservations" => "reservation",
            "bikes" | "bicycles" | "bike" => "bicycle",
            "mics" | "mic" | "microphones" => "microphone",
            "phone" => "telephone",
            "parcels" | "parcel" | "packages" => "package",
            "kids" | "children" => "child",
            "visitors" => "visitor",
            "guests" => "guest",
            "beginners" | "novices" => "beginner",
            "refrigerated" => "chilled",
            "fridge" => "refrigerator",
            "cab" => "taxi",
            "cabs" => "taxis",
            "renter" => "tenant",
            "renters" => "tenants",
            "employees" => "staff",
            "instructors" => "teachers",
            "pupils" => "students",
            "lessons" => "classes",
            "machines" => "machine",
            "permits" => "permit",
            "devices" => "device",
            "timetable" => "schedule",
            "timetables" => "schedule",
            "forms" => "form",
            "entrance" => "entry",
            "tickets" => "ticket",
            "luggage" => "baggage",
            "tubs" => "tub",
            "torches" => "flashlights",
            "helmets" => "helmet",
            "keys" => "key",
            "towels" => "towel",
            "badges" => "badge",
            "uniforms" => "uniform",
            "receipts" => "receipt",
            "schedules" => "schedule",
            "sacks" => "bags",
            "saturdays" | "sundays" | "mondays" | "tuesdays" | "wednesdays" | "thursdays"
            | "fridays" => word.trim_end_matches('s'),
            _ => word,
        };
        keys.push(word);
    }
    keys.join(" ")
}

pub(super) fn same(a: &str, b: &str) -> bool {
    let a = phrase(a);
    !a.is_empty() && a == phrase(b)
}

// Base, present singular and participle for additional event predicates.
#[rustfmt::skip]
const EVENTS: &[(&str,[&str;3])] = &[
    ("store", ["keep","keeps","kept"]), ("store", ["store","stores","stored"]),
    ("meet", ["gather","gathers","gathered"]), ("meet", ["meet","meets","met"]),
    ("start", ["begin","begins","begun"]), ("start", ["start","starts","started"]),
    ("end", ["finish","finishes","finished"]), ("end", ["end","ends","ended"]),
    ("close", ["close","closes","closed"]), ("close", ["shut","shuts","shut"]),
    ("practice", ["rehearse","rehearses","rehearsed"]), ("practice", ["practise","practises","practised"]),
    ("practice", ["practice","practices","practiced"]), ("depart", ["depart","departs","departed"]),
    ("leave", ["leave","leaves","left"]), ("leave", ["drop off","drops off","dropped off"]),
    ("return", ["return","returns","returned"]), ("return", ["give back","gives back","given back"]),
    ("reserve", ["reserve","reserves","reserved"]), ("reserve", ["set aside","sets aside","set aside"]),
    ("change", ["swap","swaps","swapped"]), ("change", ["trade","trades","traded"]),
    ("store", ["put away","puts away","put away"]), ("collect", ["fetch","fetches","fetched"]),
    ("fire", ["fire","fires","fired"]), ("replace", ["replace","replaces","replaced"]),
    ("wash", ["wash","washes","washed"]), ("clean", ["clean","cleans","cleaned"]),
    ("bill", ["bill","bills","billed"]), ("bill", ["invoice","invoices","invoiced"]),
    ("hold", ["hold","holds","held"]), ("serve", ["serve","serves","served"]),
    ("sell", ["sell","sells","sold"]), ("lend", ["lend","lends","lent"]),
    ("rent", ["rent out","rents out","rented out"]), ("fill", ["fill","fills","filled"]),
    ("wrap", ["wrap","wraps","wrapped"]), ("carry", ["carry","carries","carried"]),
    ("accept", ["accept","accepts","accepted"]), ("pack", ["pack","packs","packed"]),
    ("park", ["park","parks","parked"]), ("arrive", ["arrive","arrives","arrived"]),
    ("pair", ["match up","matches up","matched up"]), ("pair", ["pair","pairs","paired"]),
    ("turnoff", ["turn off","turns off","turned off"]), ("turnoff", ["switch off","switches off","switched off"]),
    ("retrieve", ["retrieve","retrieves","retrieved"]), ("retrieve", ["get back","gets back","gotten back"]),
    ("weigh", ["weigh","weighs","weighed"]), ("show", ["display","displays","displayed"]),
    ("show", ["show","shows","shown"]), ("provide", ["furnish","furnishes","furnished"]),
    ("accept", ["take in","takes in","taken in"]), ("publish", ["post","posts","posted"]),
    ("broadcast", ["broadcast","broadcasts","broadcast"]), ("broadcast", ["air","airs","aired"]),
    ("discard", ["discard","discards","discarded"]), ("discard", ["throw away","throws away","thrown away"]),
    ("dispatch", ["dispatch","dispatches","dispatched"]), ("dispatch", ["ship","ships","shipped"]),
    ("visit", ["visit","visits","visited"]), ("depart", ["set off","sets off","set off"]),
    ("approve", ["authorise","authorises","authorised"]),
    ("organize", ["organise","organises","organised"]),

    ("register", ["register","registers","registered"]), ("register", ["sign up","signs up","signed up"]),
    ("water", ["water","waters","watered"]),
    ("publish", ["publish","publishes","published"]),
    ("establish", ["found","founds","founded"]), ("establish", ["establish","establishes","established"]),
    ("build", ["build","builds","built"]), ("build", ["construct","constructs","constructed"]),
    ("finishwork", ["complete","completes","completed"]),
    ("launch", ["launch","launches","launched"]), ("launch", ["roll out","rolls out","rolled out"]),
    ("move", ["move","moves","moved"]), ("move", ["relocate","relocates","relocated"]),
    ("restore", ["restore","restores","restored"]), ("reopen", ["reopen","reopens","reopened"]),
    ("film", ["film","films","filmed"]), ("film", ["shoot","shoots","shot"]),
    ("join", ["join","joins","joined"]),
    ("board", ["get on","gets on","gotten on"]), ("board", ["board","boards","boarded"]),
    ("expire", ["expire","expires","expired"]), ("expire", ["run out","runs out","run out"]),
    ("hang", ["hang","hangs","hung"]), ("host", ["host","hosts","hosted"]),
    ("change", ["change","changes","changed"]), ("buy", ["purchase","purchases","purchased"]),
    ("buy", ["buy","buys","bought"]), ("collect", ["gather up","gathers up","gathered up"]),
    ("rentfrom", ["rent","rents","rented"]), ("rentfrom", ["hire","hires","hired"]),
    ("show", ["exhibit","exhibits","exhibited"]), ("show", ["put on display","puts on display","put on display"]),
    ("revise", ["amend","amends","amended"]),
    ("wash", ["launder","launders","laundered"]),
    ("ship", ["mail","mails","mailed"]), ("ship", ["post out","posts out","posted out"]),
    ("organize", ["coordinate","coordinates","coordinated"]),
    ("announce", ["announce","announces","announced"]), ("run", ["run","runs","run"]),
    ("run", ["conduct","conducts","conducted"]), ("sort", ["sort","sorts","sorted"]),
    ("test", ["test","tests","tested"]), ("label", ["mark","marks","marked"]),
    ("label", ["label","labels","labelled"]), ("perform", ["perform","performs","performed"]),
    ("measure", ["measure","measures","measured"]),
    ("rentfrom", ["lease","leases","leased"]), ("clean", ["wipe","wipes","wiped"]),
    ("photograph", ["photograph","photographs","photographed"]), ("photograph", ["take pictures of","takes pictures of","taken pictures of"]),
    ("photograph", ["take photos of","takes photos of","taken photos of"]),
    ("inspect", ["look over","looks over","looked over"]), ("discover", ["discover","discovers","discovered"]),
    ("discover", ["find","finds","found"]), ("discover", ["come across","comes across","come across"]),
    ("stack", ["stack","stacks","stacked"]), ("stack", ["pile up","piles up","piled up"]),
    ("polish", ["buff","buffs","buffed"]), ("polish", ["polish","polishes","polished"]),
    ("install", ["install","installs","installed"]), ("install", ["put in","puts in","put in"]),
    ("sew", ["sew","sews","sewn"]), ("sew", ["stitch","stitches","stitched"]),
    ("cancel", ["cancel","cancels","cancelled"]), ("cancel", ["cancel","cancels","canceled"]),
    ("cancel", ["call off","calls off","called off"]), ("delay", ["delay","delays","delayed"]),
    ("delay", ["postpone","postpones","postponed"]), ("delay", ["put off","puts off","put off"]),
    ("harvest", ["harvest","harvests","harvested"]), ("harvest", ["pick","picks","picked"]),
    ("schedule", ["schedule","schedules","scheduled"]),
    ("dispatch", ["send out","sends out","sent out"]), ("distribute", ["send out","sends out","sent out"]),
    ("screen", ["screen","screens","screened"]), ("screen", ["show","shows","shown"]),
    ("ship", ["send","sends","sent"]), ("schedule", ["arrange","arranges","arranged"]),
    ("release", ["release","releases","released"]), ("release", ["publish","publishes","published"]),
    ("close", ["lock up","locks up","locked up"]), ("start", ["commence","commences","commenced"]),
    ("occur", ["take place","takes place","taken place"]), ("occur", ["happen","happens","happened"]),
];

fn forms() -> impl Iterator<Item = (&'static str, [&'static str; 3])> {
    EVENTS.iter().copied().chain(
        actor::VERBS
            .iter()
            .map(|&(key, [base, present, _, part])| (key, [base, present, part])),
    )
}

pub(super) fn split<'a>(text: &'a str, verb: &str) -> Option<(&'a str, &'a str)> {
    let (a, b) = text.match_indices(verb).find_map(|(pos, _)| {
        Some((
            text[..pos].strip_suffix(' ')?,
            text[pos + verb.len()..].strip_prefix(' ')?,
        ))
    })?;
    (!a.is_empty() && !b.is_empty()).then_some((a, b))
}

// A constraint can follow the requested value ("in the foyer on
// Tuesdays"). Remove it only if the question explicitly contains it.
fn complement(kind: Field, action: &str, object: &str, tail: &str) -> bool {
    if object.is_empty() {
        return detail(kind, action, tail);
    }
    // A qualifier may be attached to the event before or after the
    // answer. Preserve the complete object on both sides of the verb.
    // In a clause with an explicit subject the possessive can
    // anchor that subject's own item ("the club hosts its meeting").
    let tail = if object.starts_with("the ") {
        tail.strip_prefix("its ").unwrap_or(tail)
    } else {
        tail
    };
    if let Some((base, scope)) = object.rsplit_once(" at ") {
        if let Some(event) = tail.strip_suffix(&format!(" at {scope}")) {
            if event != tail && complement(kind, action, base, event) {
                return true;
            }
        }
    }
    let mut splits = tail.match_indices(' ');
    splits.any(|(i, _)| {
        same(&tail[..i], object) && detail(kind, action, &tail[i + 1..])
            || ["on ", "at ", "in ", "for ", "during "]
                .iter()
                .any(|p| object.starts_with(p))
                && same(&tail[i + 1..], object)
                && detail(kind, action, &tail[..i])
    })
}

fn active(kind: Field, body: &str, claim: &str) -> bool {
    let Some((aux, request)) = body.split_once(' ') else {
        return false;
    };
    if !matches!(aux, "do" | "does" | "should" | "did") {
        return false;
    }
    for (key, [base, _, _]) in forms() {
        let Some((subject, object)) = split(request, base)
            .or_else(|| request.strip_suffix(&format!(" {base}")).map(|s| (s, "")))
        else {
            continue;
        };
        let action = if key == "leave" && object.is_empty() && base == "leave" {
            "depart"
        } else {
            key
        };
        if action == "depart" && !object.is_empty()
            || aux == "should" && !(action == "leave" && kind == Field::Place && !object.is_empty())
        {
            continue;
        }
        if roles::active_to_passive(kind, action, subject, object, claim, aux == "did") {
            return true;
        }
        if action == "occur" && object.is_empty() {
            let held = if aux == "did" {
                ["was held", "were held"]
            } else {
                ["is held", "are held"]
            };
            if held.iter().any(|v| {
                split(claim, v)
                    .is_some_and(|(agent, tail)| same(subject, agent) && detail(kind, action, tail))
            }) {
                return true;
            }
        }
        for (other, variants @ [inf, _, _]) in forms() {
            if other != action
                && !(action == "depart" && inf == "leave")
                && !(matches!(
                    (action, other),
                    ("hold" | "host" | "run", "hold" | "host" | "run")
                ) && object.split_whitespace().any(|w| {
                    matches!(
                        w,
                        "meeting"
                            | "meetings"
                            | "event"
                            | "events"
                            | "lectures"
                            | "concert"
                            | "concerts"
                            | "show"
                            | "talks"
                            | "classes"
                            | "workshops"
                            | "exhibition"
                            | "festival"
                            | "raffle"
                            | "tours"
                            | "tour"
                            | "training"
                            | "drills"
                            | "drill"
                            | "sessions"
                    )
                }))
            {
                continue;
            }
            if let Some((agent, tail)) = asserted(claim, variants, aux == "did") {
                if same(subject, agent) && complement(kind, action, object, tail) {
                    return true;
                }
            }
        }
    }
    roles::regular(kind, aux, request, claim)
}

// Past participles are valid in the passive, but "has chosen"
// and "chose" need different boundaries in an active statement.
fn asserted<'a>(
    claim: &'a str,
    [base, third, part]: [&str; 3],
    past: bool,
) -> Option<(&'a str, &'a str)> {
    if !past {
        return split(claim, base).or_else(|| split(claim, third));
    }
    let past = match part {
        "run" => "ran",
        "sewn" => "sewed",
        "come across" => "came across",
        "taken pictures of" => "took pictures of",
        "taken photos of" => "took photos of",
        "chosen" => "chose",
        "begun" => "began",
        "given out" => "gave out",
        "given back" => "gave back",
        "overseen" => "oversaw",
        "written" => "wrote",
        "taken place" => "took place",
        "shown" => "showed",
        "thrown away" => "threw away",
        "gotten back" => "got back",
        _ => part,
    };
    split(claim, past)
}

// An agent expressed as a host in the question must be the subject
// of the corresponding active assertion. A passive retains tense.
fn passive(kind: Field, body: &str, claim: &str) -> bool {
    let Some((aux, request)) = body.split_once(' ') else {
        return false;
    };
    let past = matches!(aux, "was" | "were");
    if !past && !matches!(aux, "is" | "are") {
        return false;
    }
    if roles::passive_with_agent(kind, request, claim, past)
        || roles::regular_passive(kind, request, claim, past)
    {
        return true;
    }
    let passive = if past { ["was", "were"] } else { ["is", "are"] };
    let patient = passive.iter().find_map(|v| split(claim, v));
    for (key, [_, _, part]) in forms() {
        let Some((item, host)) = request
            .strip_suffix(&format!(" {part}"))
            .map(|s| (s, None))
            .or_else(|| {
                split(request, part).and_then(|(item, rest)| {
                    rest.strip_prefix("at ").map(|host| (item, Some(host)))
                })
            })
        else {
            continue;
        };
        if host.is_none() && key == "hold" {
            let occurs = if past { "took place" } else { "takes place" };
            if split(claim, occurs)
                .is_some_and(|(event, tail)| same(item, event) && detail(kind, key, tail))
            {
                return true;
            }
        }
        for (action, variants) in forms().filter(|(action, _)| *action == key) {
            if let Some((agent, tail)) = asserted(claim, variants, past) {
                if host.map_or_else(|| plain_source(agent), |h| same(agent, h))
                    && complement(kind, action, item, tail)
                {
                    return true;
                }
            }
            if let (None, Some((object, rest))) = (host, patient) {
                if same(item, object)
                    && rest
                        .strip_prefix(variants[2])
                        .and_then(|s| s.strip_prefix(' '))
                        .is_some_and(|s| detail(kind, action, s))
                {
                    return true;
                }
            }
        }
    }
    false
}

fn normalize(s: &str) -> String {
    let mut s = format!(" {s} ");
    for (from, to) in [
        (" in the cold season ", " in winter "),
        (" at nightfall ", " at dusk "),
        (" after dark ", " at night "),
        (" on request ", " by request "),
        (" fortnightly ", " every two weeks "),
        (" every fortnight ", " every two weeks "),
        (" at no charge ", " for free "),
        (" free of charge ", " for free "),
        (" business customers ", " corporate clients "),
        (" business clients ", " corporate clients "),
        (" novice swimmers ", " beginners "),
        (" sewing circle ", " sewing group "),
        (" mobile library ", " bookmobile "),
        (" new members ", " newcomers "),
        (" card stock ", " card "),
        (" business days ", " working days "),
        (" during winter ", " in winter "),
        (" during summer ", " in summer "),
        (" during spring ", " in spring "),
        (" during autumn ", " in autumn "),
        (" each week ", " every week "),
        (" each month ", " every month "),
        (" yearly ", " annually "),
        (" get together ", " meet "),
        (" public talks ", " public lectures "),
        (" public talk ", " public lecture "),
        (" gets together ", " meets "),
    ] {
        if s.contains(from) {
            s = s.replace(from, to);
        }
    }
    s.trim().to_owned()
}

#[rustfmt::skip]
const CLAUSE_EXCLUSIONS: &[&str] = &[
    "and", "or", "but", "if", "not", "might", "may", "no", "never", "allegedly", "probably",
    "maybe", "unless", "except", "instead", "previously", "usually", "should", "must", "can",
    "will", "would", "could", "only", "while", "possibly", "perhaps", "denies", "doubts", "nobody",
    "someone",
];

pub(super) fn matches(q: &str, sentence: &str) -> bool {
    if ![
        "in which ",
        "in what ",
        "on which ",
        "where ",
        "when ",
        "how frequently ",
        "at what time ",
        "on what day ",
        "what time ",
        "how often ",
        "why ",
        "what ",
        "how do",
        "how did ",
        "how is ",
        "how are ",
        "how was ",
        "how were ",
        "which ",
    ]
    .iter()
    .any(|s| q.starts_with(s))
    {
        return false;
    }
    let claim = sentence.trim_end_matches(['.', '!']).to_lowercase();
    let adjusted;
    let (q, claim) = if let Some((prefix, rest)) = claim.split_once(", ") {
        if let Some(body) = roles::fronted(q, prefix) {
            adjusted = body;
            (adjusted.as_str(), rest)
        } else if (q.starts_with("when ") && detail(Field::When, "", prefix))
            || (q.starts_with("where ") && detail(Field::Place, "", prefix))
            || (q.starts_with("why ") && detail(Field::Reason, "", prefix))
        {
            adjusted = format!("{rest} {prefix}");
            (q, adjusted.as_str())
        } else {
            return false;
        }
    } else {
        (q, claim.as_str())
    };
    if claim.contains([',', ';', '?'])
        || claim
            .split_whitespace()
            .any(|w| CLAUSE_EXCLUSIONS.contains(&w))
    {
        return false;
    }
    let claim = normalize(claim);
    let q = normalize(q);
    if means::matches(&q, &claim)
        || stored(&q, &claim)
        || direction(&q, &claim)
        || container(&q, &claim)
        || instrument(&q, &claim)
        || service(&q, &claim)
        || selection(&q, &claim)
    {
        return true;
    }
    let Some((kind, body)) = [
        ("where ", Field::Place),
        ("what year ", Field::Year),
        ("which year ", Field::Year),
        ("in what year ", Field::Year),
        ("in which year ", Field::Year),
        ("what day ", Field::Day),
        ("which day ", Field::Day),
        ("on which day ", Field::Day),
        ("when ", Field::When),
        ("how frequently ", Field::Frequency),
        ("at what time ", Field::Clock),
        ("on what day ", Field::Day),
        ("what time ", Field::Clock),
        ("how often ", Field::Frequency),
        ("why ", Field::Reason),
        ("how ", Field::Method),
    ]
    .into_iter()
    .find_map(|(p, k)| q.strip_prefix(p).map(|body| (k, body))) else {
        return false;
    };
    roles::hosted(kind, body, &claim)
        || kind == Field::When && reserved(body, &claim)
        || kind == Field::Place && location(body, &claim)
        || active(kind, body, &claim)
        || passive(kind, body, &claim)
}

#[rustfmt::skip]
const SUBJECT_EXCLUSIONS: &[&str] = &[
    "it", "i", "you", "we", "they", "she", "he", "is", "are", "was", "were", "to", "in", "on",
    "at", "from", "who", "that", "believes", "said", "says", "thinks", "claims", "reports",
    "after", "before", "another", "some", "few",
];

// An agent after a passive is not a service location. A cardinal
// followed by a counted object is not a clock reading.
pub(super) fn incompatible(q: &str, lower: &str) -> bool {
    if ["what day ", "which day ", "on which day "]
        .iter()
        .any(|p| q.starts_with(p))
        && has_clock(lower)
        && !evidence::weekday(lower)
    {
        return true;
    }
    // A schedule restricted to a particular group cannot establish
    // the general schedule, even when the time and weekday are present.
    if [
        "what time ",
        "when ",
        "what day ",
        "which day ",
        "how often ",
        "how frequently ",
    ]
    .iter()
    .any(|prefix| q.starts_with(prefix))
    {
        // Treat parentheses as word separators in both the schedule and the group name.
        let normalize = |text: &str| {
            text.split(|c: char| c.is_whitespace() || matches!(c, '(' | ')'))
                .filter(|word| !word.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        };
        let statement = normalize(lower.trim_end_matches(['.', '!', ';']));
        let restriction = statement
            .split_once(" only for ")
            .map(|(_, scope)| scope)
            .or_else(|| {
                statement
                    .strip_suffix(" only")?
                    .rsplit_once(" for ")
                    .map(|(_, scope)| scope)
            })
            .or_else(|| {
                statement
                    .strip_prefix("for ")?
                    .split_once(" only, ")
                    .map(|(scope, _)| scope)
            });
        if let Some(group) = restriction {
            let question = normalize(q.trim_end_matches('?'));
            if !format!(" {question} ").contains(&format!(" {group} ")) {
                return true;
            }
        }
    }
    if q.starts_with("where ") && lower.contains(" by ") {
        if let Some((clause, _)) = lower.split_once(" by ") {
            if clause
                .rsplit_once(" is ")
                .or_else(|| clause.rsplit_once(" are "))
                .or_else(|| clause.rsplit_once(" was "))
                .or_else(|| clause.rsplit_once(" were "))
                .is_some_and(|(_, predicate)| {
                    (!predicate.contains(' ') && predicate.ends_with("ed"))
                        || forms().any(|(_, f)| predicate == f[2])
                })
            {
                // A "by" phrase can be followed by a real location,
                // but then require the entire agent and event to bind.
                return !(q.starts_with("where do ")
                    || q.starts_with("where does ")
                    || q.starts_with("where did "))
                    || !matches(q.trim_end_matches('?'), lower);
            }
        }
    }
    if q.starts_with("what time ") || q.starts_with("when ") {
        if let Some((_, tail)) = lower.trim_end_matches(['.', '!']).rsplit_once(" at ") {
            if let Some((hour, rest)) = tail.split_once(' ') {
                return is_number(hour)
                    && !matches!(
                        rest.split_whitespace().next(),
                        Some(
                            "am" | "pm"
                                | "a.m."
                                | "p.m."
                                | "p.m"
                                | "a.m"
                                | "o'clock"
                                | "past"
                                | "to"
                                | "each"
                                | "every"
                                | "on"
                                | "in"
                                | "before"
                                | "after"
                                | "until"
                                | "during"
                                | "and"
                                | "sharp"
                                | "daily"
                                | "today"
                                | "tomorrow"
                                | "this"
                                | "tonight"
                        )
                    );
            }
        }
    }
    false
}

#[rustfmt::skip]
const SOURCES: &[&str] = &[
    "staff", "employees", "tenants", "residents", "club", "school", "archive", "council",
    "committee", "company", "team", "management", "workers", "volunteers", "organizers",
    "organisers", "caretaker", "manager", "instructors", "teachers", "guides", "association",
    "crew", "hostel", "firm", "bank","receptionist","receptionists","attendants","students",
];

// If no actor appears in the question, a clause embedded in another
// assertion cannot supply the missing agent.
pub(super) fn plain_source(agent: &str) -> bool {
    let mut words = agent.split_whitespace();
    let Some(last) = words.next_back() else {
        return false;
    };
    if words.clone().count() > 4 || words.any(|w| SUBJECT_EXCLUSIONS.contains(&w)) {
        return false;
    }
    PLACES.contains(&last) || SOURCES.contains(&last)
}

// The auxiliary in the question selects the tense. Permit regular
// inflections for verbs outside the closed synonym inventory.
pub(super) fn inflected(base: &str, predicate: &str, past: bool) -> bool {
    if past {
        let irregular = match base {
            "buy" => "bought",
            "speak" => "spoke",
            "send" => "sent",
            "give" => "gave",
            "see" => "saw",
            "meet" => "met",
            "lend" => "lent",
            "tell" => "told",
            "teach" => "taught",
            "pay" => "paid",
            "choose" => "chose",
            "write" => "wrote",
            "bring" => "brought",
            "make" => "made",
            "take" => "took",
            "leave" => "left",
            "build" => "built",
            "hold" => "held",
            "sell" => "sold",
            _ => "",
        };
        if !irregular.is_empty() {
            return predicate == irregular;
        }
        predicate.strip_suffix("ed") == Some(base)
            || predicate
                .strip_suffix("ed")
                .and_then(|stem| stem.strip_prefix(base))
                .is_some_and(|last| last.len() == 1 && base.ends_with(last))
            || base.ends_with('e') && predicate.strip_suffix('d') == Some(base)
            || base.ends_with('y') && predicate.strip_suffix("ied") == base.strip_suffix('y')
    } else {
        predicate == base
            || predicate.strip_suffix('s') == Some(base)
            || predicate.strip_suffix("es") == Some(base)
            || base.ends_with('y') && predicate.strip_suffix("ies") == base.strip_suffix('y')
    }
}
