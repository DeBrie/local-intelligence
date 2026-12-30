//! Bind the number immediately after a predicate to the requested noun
//! phrase. Keep qualifiers in order, including limits per person or period.
use super::super::lexicon::singular;
use super::is_number;

#[rustfmt::skip]
const COUNTABLE_VERBS: &[&str] = &[
    "borrow", "request", "reserve", "carry", "bring", "take", "include", "receive", "provide",
    "contain", "allow", "accommodate", "seat", "visit", "issue", "supply", "distribute", "keep",
    "offer",
];

#[rustfmt::skip]
const CLAUSE_EXCLUSIONS: &[&str] = &[
    "and", "or", "but", "if", "unless", "except", "only", "not", "never", "might", "could",
    "would", "should", "formerly", "will",
];

pub(super) fn matches(q: &str, sentence: &str) -> bool {
    let Some(q) = q.trim_end_matches('?').strip_prefix("how many ") else {
        return false;
    };
    let lower = sentence.to_lowercase();
    let source = lower.trim_end_matches('.');
    // Move a fronted scope phrase only when the question repeats
    // the complete phrase after the assertion.
    let (q, source) = if let Some((context, clause)) = source.split_once(", ") {
        let Some(request) = q.strip_suffix(context).and_then(|s| s.strip_suffix(' ')) else {
            return false;
        };
        if !matches!(
            context.split_whitespace().next(),
            Some("in" | "at" | "on" | "by" | "before" | "after" | "during" | "last" | "this")
        ) || context.contains(',')
        {
            return false;
        }
        (request, clause)
    } else {
        (q, source)
    };
    if source.contains([',', ';', ':', '?', '/', '–', '—'])
        || source
            .split_whitespace()
            .any(|w| CLAUSE_EXCLUSIONS.contains(&w))
    {
        return false;
    }
    let q = normalize(q);
    let source = normalize(source);
    let words: Vec<_> = source.split_whitespace().collect();
    // A year shared with the named study is a qualifier. It is never
    // the measured quantity, and a different year must still fail.
    let dated = words.first().is_some_and(|w| {
        w.len() == 4
            && is_number(w)
            && q.split_once(" did ")
                .is_some_and(|(_, rest)| rest.split_whitespace().next() == Some(*w))
    });
    let mut numbers = words
        .iter()
        .enumerate()
        .skip(usize::from(dated))
        .filter(|(_, w)| is_number(w));
    let Some((n, _)) = numbers.next() else {
        return false;
    };
    if numbers.next().is_some() || n + 1 >= words.len() {
        return false;
    }
    if n == 0 && words.len() >= 4 && words[1..].join(" ") == q && !q.starts_with("per ") {
        // A counted subject is already in declarative order.
        return true;
    }
    if source.contains(" being ") {
        return progressive(&q, &source, n);
    }
    if n == 0 {
        return false;
    }
    let before = &words[..n];
    let after = words[n + 1..].join(" ");
    if let Some(inventory) = inventory(&q) {
        return inventory.matches(before, &after);
    }
    if let Some(receipt) = receipt(&q) {
        return receipt.matches(before, &after);
    }
    // "How many parcels had X packed?" -> "X had packed N parcels".
    // Match every token on both sides of the auxiliary and number.
    for aux in ["had", "have", "has", "is", "are", "were", "was"] {
        if let Some((item, action)) = q.split_once(&format!(" {aux} ")) {
            if let [actor @ .., a, verb] = before {
                if *a == aux
                    && plain_actor(&actor.join(" "))
                    && (if matches!(aux, "had" | "has" | "have") {
                        verb.ends_with("ed")
                    } else {
                        verb.ends_with("ing")
                    })
                {
                    if let Some(task) = action
                        .strip_prefix(&actor.join(" "))
                        .and_then(|s| s.strip_prefix(' '))
                    {
                        let (v, scope) = task.split_once(' ').unwrap_or((task, ""));
                        return v == *verb && object_and_scope(item, scope, &after);
                    }
                }
            }
        }
    }
    if let Some((item, body)) = q.split_once(" did ") {
        return past_request(body).is_some_and(|(actor, verb, scope)| {
            completed(item, actor, verb, scope, before, &after)
        });
    }
    if let Some((item, package)) = package_request(&q) {
        // The contents belong to the package, not to its supplier.
        let subject = match before {
            [subject @ .., "include" | "contain"]
            | [subject @ .., "come", "with"]
            | [subject @ .., "is" | "are", "supplied" | "provided" | "packed", "with"] => subject,
            _ => &[],
        };
        let subject = subject.strip_prefix(&["per"]).unwrap_or(subject).join(" ");
        if plain_actor(&subject)
            && package.strip_prefix("per ").unwrap_or(package) == subject
            && object_and_scope(item, "", &after)
        {
            return true;
        }
        // A package may itself include the item, or the provider may
        // include it with the package. Bind named providers separately.
        let [provider @ .., "include"] = before else {
            return false;
        };
        let provider = provider.join(" ");
        if let Some((plan, venue)) = package.rsplit_once(" at ") {
            return provider == venue
                && (bundled(item, plan, &after)
                    || plan
                        .strip_suffix(" session")
                        .is_some_and(|kind| bundled(item, &format!("{kind} booking"), &after)));
        }
        return plain_actor(&provider) && bundled(item, package, &after);
    }
    if let Some((item, scope)) = q
        .split_once(" are reserved ")
        .or_else(|| q.split_once(" are reserve "))
    {
        let [actor @ .., "reserve"] = before else {
            return false;
        };
        return plain_actor(&actor.join(" ")) && object_and_scope(item, scope, &after);
    }
    for aux in [" does ", " do ", " can ", " may "] {
        let Some((item, body)) = q.split_once(aux) else {
            continue;
        };
        let permission = matches!(aux, " can " | " may ");
        if permission {
            if let Some((borrower, lender)) = body.split_once(" borrow from ") {
                if loan(item, borrower, lender, before, &after) {
                    return true;
                }
            }
            if let [carrier @ .., "allow"] = before {
                // The named carrier and per-traveller allowance must both
                // match. An allowance per booking is a different limit.
                if let Some((person, service)) = body
                    .split_once(" take on ")
                    .or_else(|| body.split_once(" bring on "))
                {
                    let person = person.strip_prefix("per ").unwrap_or(person);
                    let person = if person == "person" {
                        "passenger"
                    } else {
                        person
                    };
                    return carrier.join(" ") == service && after == format!("{item} per {person}");
                }
            }
        }
        let Some((verb, actor)) = before.split_last() else {
            return false;
        };
        let actor = match actor {
            [who @ .., "can" | "may"] if permission => who,
            _ if permission => return false,
            _ => actor,
        };
        let actor = actor.join(" ");
        // In a permission statement, a generic plural ("members may")
        // refers to each member. Do not drop per-unit limits on objects.
        let (body, actor) = if permission {
            (
                body.strip_prefix("per ").unwrap_or(body),
                actor.strip_prefix("per ").unwrap_or(&actor),
            )
        } else {
            (body, actor.as_str())
        };
        if !plain_actor(actor) {
            return false;
        }
        let Some(request) = body.strip_prefix(actor).and_then(|s| s.strip_prefix(' ')) else {
            return false;
        };
        let (action, scope) = request.split_once(' ').unwrap_or((request, ""));
        let equivalent = match (*verb, action) {
            ("issue" | "supply", "provide") => true,
            ("reserve", "hold") => scope.starts_with("for "),
            ("cover", "visit") => actor.split_whitespace().last() == Some("tour"),
            _ => *verb == action && COUNTABLE_VERBS.contains(&action),
        };
        return equivalent && object_and_scope(item, scope, &after);
    }
    false
}

// Keep the holder, counted noun and any qualification together. Only
// permanent fixtures imply a location, and only employment implies staff.
struct Inventory<'a> {
    item: &'a str,
    holder: &'a str,
    staff: bool,
}

fn inventory(q: &str) -> Option<Inventory<'_>> {
    let (item, holder, staff) = if let Some((item, holder)) = q.split_once(" work for ") {
        (item, holder, true)
    } else if let Some((item, holder)) = q.split_once(" are there at ") {
        (item, holder, false)
    } else {
        let (item, body) = q.split_once(" does ")?;
        if let Some(holder) = body.strip_suffix(" have on staff") {
            (item, holder, true)
        } else {
            (item, body.strip_suffix(" have")?, false)
        }
    };
    if !staff
        && !matches!(
            item.split_whitespace().last()?,
            "entrance" | "exit" | "lift" | "bay" | "room" | "berth" | "gate" | "platform"
        )
    {
        return None;
    }
    (plain_actor(holder) && plain_actor(item)).then_some(Inventory {
        item,
        holder,
        staff,
    })
}

impl Inventory<'_> {
    fn matches(&self, before: &[&str], after: &str) -> bool {
        if !self.staff && matches!(before, ["there", "are" | "is"]) {
            return after == format!("{} at {}", self.item, self.holder);
        }
        let Some((verb, holder)) = before.split_last() else {
            return false;
        };
        if holder.join(" ") != self.holder {
            return false;
        }
        if self.staff {
            return *verb == "employ" && after == self.item;
        }
        if *verb != "has" && *verb != "have" {
            return false;
        }
        if after == self.item {
            return true;
        }
        // Only a designated user or vehicle can move into a purpose phrase.
        self.item.split_once(' ').is_some_and(|(user, fixture)| {
            matches!(
                user,
                "staff"
                    | "visitor"
                    | "customer"
                    | "passenger"
                    | "spectator"
                    | "vehicle"
                    | "boat"
                    | "motorboat"
                    | "bicycle"
            ) && !fixture.contains(' ')
                && after == format!("{fixture} for {user}")
        })
    }
}

fn package_request(q: &str) -> Option<(&str, &str)> {
    if let Some((item, body)) = q.split_once(" does ").or_else(|| q.split_once(" do ")) {
        return [" include", " contain", " come with"]
            .iter()
            .find_map(|verb| body.strip_suffix(verb).map(|subject| (item, subject)));
    }
    q.split_once(" come with ")
        .or_else(|| q.split_once(" are included in "))
        .or_else(|| q.split_once(" are included with "))
        .or_else(|| q.split_once(" are supplied with "))
        .or_else(|| q.split_once(" are provided with "))
}

struct Receipt<'a> {
    item: &'a str,
    recipient: &'a str,
    sender_and_scope: Option<&'a str>,
    tail: &'a str,
    past: bool,
}

fn receipt(q: &str) -> Option<Receipt<'_>> {
    let (aux, (item, body)) = [
        " does ", " do ", " did ", " is ", " are ", " was ", " were ",
    ]
    .into_iter()
    .find_map(|aux| q.split_once(aux).map(|parts| (aux, parts)))?;
    let active = matches!(aux, " does " | " do " | " did ");
    let verbs: &[&str] = if active {
        &["receive"]
    } else {
        &["given", "issued", "supplied with", "provided with"]
    };
    let (recipient, tail) = verbs.iter().find_map(|verb| {
        let (who, rest) = body.split_once(&format!(" {verb}"))?;
        (plain_actor(who) && (rest.is_empty() || rest.starts_with(' ')))
            .then_some((who, rest.trim()))
    })?;
    Some(Receipt {
        item,
        recipient,
        sender_and_scope: tail.strip_prefix(if active { "from " } else { "by " }),
        tail,
        past: matches!(aux, " did " | " was " | " were "),
    })
}

impl Receipt<'_> {
    fn matches(&self, before: &[&str], after: &str) -> bool {
        // A receiver-led clause keeps the entire tail in place. Change
        // only the agent marker when switching active and passive voice.
        let receiver = self.recipient;
        let prep = match (before, self.past) {
            ([who @ .., "receive"], false) | ([who @ .., "received" | "got"], true)
                if who.join(" ") == receiver =>
            {
                Some("from")
            }
            ([who @ .., "is" | "are", "given" | "issued"], false)
            | ([who @ .., "was" | "were", "given" | "issued"], true)
            | ([who @ .., "is" | "are", "supplied" | "provided", "with"], false)
            | ([who @ .., "was" | "were", "supplied" | "provided", "with"], true)
                if who.join(" ") == receiver =>
            {
                Some("by")
            }
            _ => None,
        };
        let object = |suffix: &str| {
            let suffix = suffix.trim_end();
            if suffix.is_empty() {
                object_and_scope(self.item, "", after)
            } else {
                after
                    .strip_suffix(&format!(" {suffix}"))
                    .is_some_and(|noun| object_and_scope(self.item, "", noun))
            }
        };
        if let Some(prep) = prep {
            let tail = self.sender_and_scope.map(|s| format!("{prep} {s}"));
            return object(tail.as_deref().unwrap_or(self.tail));
        }

        // "The club gives each steward N" and "The club gives N to each
        // steward". Bind the sender first, preserving all following scope.
        let Some(tail) = self.sender_and_scope else {
            return false;
        };
        let Some(i) = before.iter().position(|v| {
            matches!(
                (*v, self.past),
                ("give" | "issue" | "provide" | "supply", false)
                    | ("gave" | "issued" | "provided" | "supplied", true)
            )
        }) else {
            return false;
        };
        let sender = before[..i].join(" ");
        if !plain_actor(&sender) {
            return false;
        }
        let scope = if tail == sender {
            ""
        } else if let Some(s) = tail.strip_prefix(&sender).and_then(|s| s.strip_prefix(' ')) {
            s
        } else {
            return false;
        };
        let target = before[i + 1..].join(" ");
        if target.is_empty() {
            return object(&format!("to {receiver} {scope}"));
        }
        let expected = match before[i] {
            "give" | "gave" | "issue" | "issued" => receiver.to_owned(),
            _ => format!("{receiver} with"),
        };
        target == expected && object(scope)
    }
}

#[rustfmt::skip]
const PACKAGING: &[&str] = &[
    "packet", "box", "bag", "bottle", "loaf", "pack", "carton", "bundle", "roll", "can", "pair",
    "sheet",
];

// "A packet of seeds" counts packets. Never invert the roles of
// container and contents, or accept a quantity of the contents alone.
fn object_and_scope(item: &str, scope: &str, after: &str) -> bool {
    let mut forms = vec![item.to_owned()];
    if matches!(item, "hardback" | "paperback" | "hardcover") && scope.starts_with("of ") {
        forms.push(format!("{item} copy"));
    }
    if let Some(noun) = item
        .strip_suffix(" in first row")
        .or_else(|| item.strip_suffix(" in front row"))
    {
        forms.push(format!("front row {noun}"));
    }
    if let Some((unit, contents)) = item.split_once(" of ") {
        if matches!(
            unit,
            "loaf" | "bottle" | "box" | "bag" | "packet" | "carton" | "roll" | "bundle"
        ) {
            forms.push(format!("{contents} {unit}"));
        }
    }
    if let Some(place) = item.strip_suffix(" key") {
        forms.push(format!("key to {place}"));
    }
    if let Some((contents, unit)) = item.rsplit_once(' ') {
        if PACKAGING.contains(&unit) {
            forms.push(format!("{unit} of {contents}"));
        }
    }
    let mut scopes = vec![scope.to_owned()];
    if let Some(target) = scope.strip_prefix("for per ") {
        scopes.push(format!("per {target}"));
        scopes.push(format!("to per {target}"));
    } else if let Some(target) = scope.strip_prefix("per ") {
        scopes.push(format!("for per {target}"));
        scopes.push(format!("to per {target}"));
    }
    if let Some(target) = scope.strip_prefix("for ") {
        if let Some((recipient, owner)) = target.split_once(" of ") {
            scopes.push(format!("for {owner}'s {recipient}"));
        }
        if !target.starts_with("per ") {
            scopes.push(format!("for per {target}"));
        }
    }
    forms.iter().any(|object| {
        scopes
            .iter()
            .any(|scope| after == format!("{object} {scope}").trim_end())
    })
}

#[rustfmt::skip]
const SUBJECT_EXCLUSIONS: &[&str] = &[
    "in", "on", "at", "for", "during", "from", "before", "after", "can", "may", "must", "to",
    "usually", "sometimes", "previously", "rarely", "temporarily", "normally", "seldom", "claims",
    "claim", "say", "that", "because", "when", "while",
];

fn plain_actor(actor: &str) -> bool {
    !actor.is_empty()
        && actor.split_whitespace().count() <= 5
        && !actor
            .split_whitespace()
            .any(|w| SUBJECT_EXCLUSIONS.contains(&w))
}

fn bundled(item: &str, package: &str, after: &str) -> bool {
    let Some(scope) = after.strip_prefix(item) else {
        return false;
    };
    [" with per ", " in per ", " with ", " per "]
        .iter()
        .any(|p| scope.strip_prefix(p) == Some(package))
}

#[rustfmt::skip]
const ARTICLE_CONTEXTS: &[&str] = &[
    "do", "does", "did", "can", "may", "on", "in", "at", "with", "per", "to", "for", "from", "of",
    "is", "are", "was", "were", "by",
];

fn normalize(text: &str) -> String {
    let mut text = text.replace('’', "'");
    // Never split a numeric modifier such as "six-person" into a count.
    if text
        .split_whitespace()
        .any(|w| w.split_once('-').is_some_and(|(a, _)| is_number(a)))
    {
        return String::new();
    }
    text = format!(" {} ", text.replace('-', " "));
    for (from, to) in [
        (" hand out ", " distribute "),
        (" handed out ", " distributed "),
        (" turn in ", " submit "),
        (" turned in ", " submitted "),
        (" pick up ", " collect "),
        (" picked up ", " collected "),
        (" check out ", " borrow "),
        (" checked out ", " borrowed "),
        (" at a time ", " simultaneously "),
        (" at once ", " simultaneously "),
        (" have out on loan ", " borrow "),
        (" have on loan ", " borrow "),
        (" hold back ", " reserve "),
        (" holds back ", " reserve "),
        (" sets aside ", " reserve "),
        (" set aside ", " reserve "),
        (" afternoon shows ", " matinees "),
        (" afternoon performances ", " matinees "),
        (" practice session ", " rehearsal session "),
    ] {
        text = text.replace(from, to);
    }
    let words: Vec<_> = text.split_whitespace().collect();
    words
        .iter()
        .enumerate()
        .filter_map(|(i, &word)| {
            // Interpret "flat" as a dwelling only in the allowance unit.
            if i + 1 == words.len() && i > 0 && matches!(words[i - 1], "per" | "each" | "every") {
                match word {
                    "flats" | "flat" => return Some("apartment"),
                    "pupils" | "pupil" => return Some("student"),
                    _ => {}
                }
            }
            // Treat A as a label unless it starts a noun phrase.
            let label = word == "a" && i > 0 && !ARTICLE_CONTEXTS.contains(&words[i - 1]);
            (label || !matches!(word, "a" | "an" | "the")).then_some(word)
        })
        .map(|w| match w {
            "bikes" | "bike" | "bicycles" => "bicycle",
            "mic" | "mics" => "microphone",
            "telephone" => "phone",
            "renter" | "renters" => "tenant",
            "class" | "classes" | "lessons" => "lesson",
            "students" | "pupils" => "student",
            "every" | "each" => "per",
            "loaves" => "loaf",
            "copies" => "copy",
            "coaches" => "coach",
            "does" | "this" | "census" | "has" => w,
            "carries" => "carry",
            "supplies" => "supply",
            "receives" | "get" | "gets" => "receive",
            _ => singular(w),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

// The number belongs to the receiver in "X gives Y three ...".
pub(super) fn reversed(question: &str, lower: &str) -> bool {
    let Some(body) = question.strip_prefix("how many ") else {
        return false;
    };
    // Keyword overlap alone cannot establish tense or the direction of a transfer.
    let request = normalize(body.trim_end_matches('?'));
    if receipt(&request).is_some() || inventory(&request).is_some() {
        return !matches(question, lower);
    }
    // The keyword path normalizes "one borrower" to "per borrower".
    // It must not accept an unqualified group total or a past loan.
    if body.contains(" borrow from ")
        && (body.contains(" can ") || body.contains(" may "))
        && lower
            .split_whitespace()
            .any(|w| matches!(w, "lend" | "lends" | "lent" | "loans" | "loaned"))
    {
        return !matches(question, lower);
    }
    // A present-tense policy, a plan, or a different recipient must
    // not answer a question about a completed transaction by word overlap.
    if let Some((item, request)) = body.trim_end_matches('?').split_once(" did ") {
        if !matches!(
            item,
            "times" | "hours" | "days" | "weeks" | "months" | "years"
        ) && past_request(&normalize(request)).is_some()
        {
            return !matches(question, lower);
        }
    }
    let Some((_, request)) = body
        .split_once(" do ")
        .or_else(|| body.split_once(" does "))
    else {
        return false;
    };
    let Some((sender, _)) = request.split_once(" give ") else {
        return false;
    };
    let Some((subject, _)) = lower
        .split_once(" gives ")
        .or_else(|| lower.split_once(" give "))
    else {
        return false;
    };
    normalize(subject) != normalize(sender)
}

// Keep tense explicit. The general-purpose lemma deliberately collapses
// present and past forms, which cannot establish a completed transaction.
#[rustfmt::skip]
const PAST: &[(&str, &str)] = &[
    ("accept", "accepted"), ("approve", "approved"), ("assemble", "assembled"),
    ("borrow", "borrowed"), ("bring", "brought"), ("build", "built"),
    ("buy", "bought"), ("buy", "purchased"), ("purchase", "bought"), ("purchase", "purchased"),
    ("carry", "carried"), ("collect", "collected"), ("complete", "completed"),
    ("deliver", "delivered"), ("distribute", "distributed"), ("donate", "donated"),
    ("give", "gave"), ("issue", "issued"), ("install", "installed"), ("lend", "lent"),
    ("make", "made"), ("order", "ordered"), ("pack", "packed"), ("perform", "performed"),
    ("record", "recorded"), ("spot", "spotted"), ("observe", "observed"), ("count", "counted"),
    ("plant", "planted"), ("prepare", "prepared"), ("print", "printed"),
    ("produce", "produced"), ("provide", "provided"), ("publish", "published"),
    ("receive", "received"), ("receive", "got"), ("repair", "repaired"),
    ("request", "requested"), ("reserve", "reserved"), ("return", "returned"),
    ("sell", "sold"), ("send", "sent"), ("ship", "shipped"), ("sign", "signed"),
    ("submit", "submitted"), ("supply", "supplied"), ("take", "took"), ("use", "used"),
    ("visit", "visited"), ("win", "won"), ("write", "wrote"),
];

fn past_request(body: &str) -> Option<(&str, &str, &str)> {
    body.match_indices(' ').find_map(|(i, _)| {
        let actor = &body[..i];
        let request = &body[i + 1..];
        let (verb, scope) = request.split_once(' ').unwrap_or((request, ""));
        (plain_actor(actor) && PAST.iter().any(|&(v, _)| v == verb)).then_some((actor, verb, scope))
    })
}

fn completed(
    item: &str,
    actor: &str,
    verb: &str,
    scope: &str,
    before: &[&str],
    after: &str,
) -> bool {
    // A study may name its location after the observed count rather
    // than before the subject ("the coast census" / "census on the coast").
    if let [year, study, past] = before {
        if year.len() == 4
            && is_number(year)
            && matches!(
                *study,
                "survey" | "census" | "study" | "audit" | "inspection"
            )
            && scope.is_empty()
            && PAST.contains(&(verb, *past))
        {
            if let Some((prep, place)) = after
                .strip_prefix(item)
                .and_then(|s| s.strip_prefix(' '))
                .and_then(|s| s.split_once(' '))
            {
                if matches!(prep, "in" | "on" | "at" | "along")
                    && actor == format!("{year} {place} {study}")
                {
                    return true;
                }
            }
        }
    }
    let before = before.join(" ");
    if let ("borrow", Some(provider)) = (verb, scope.strip_prefix("from ")) {
        if plain_actor(provider)
            && ((before == format!("{provider} lent {actor}") && object_and_scope(item, "", after))
                || (before == format!("{provider} lent")
                    && object_and_scope(item, &format!("to {actor}"), after)))
        {
            return true;
        }
    }
    let Some(action) = before
        .strip_prefix(actor)
        .and_then(|tail| tail.strip_prefix(' '))
    else {
        return false;
    };
    let (past, indirect) = action.split_once(' ').unwrap_or((action, ""));
    if !PAST.contains(&(verb, past)) {
        return false;
    }
    if indirect.is_empty() && object_and_scope(item, scope, after) {
        return true;
    }
    // "X sent Y three parcels" and "X sent three parcels to Y".
    if !matches!(verb, "give" | "send" | "lend" | "issue" | "bring") {
        return false;
    }
    let recipient = scope.strip_prefix("to ").unwrap_or(scope);
    plain_actor(recipient)
        && ((indirect == recipient && object_and_scope(item, "", after))
            || (indirect.is_empty() && object_and_scope(item, &format!("to {recipient}"), after)))
}

// A total loaned to a group does not prove an individual allowance.
// Require a per-borrower marker as well as the entire requested period.
fn loan(item: &str, borrower: &str, lender: &str, before: &[&str], after: &str) -> bool {
    let borrower = borrower
        .strip_prefix("per ")
        .or_else(|| borrower.strip_prefix("one "))
        .unwrap_or(borrower);
    // A stated maximum answers "can borrow", not "did borrow".
    let before = before.strip_suffix(&["up", "to"]).unwrap_or(before);
    let (provider, period) = loan_period(lender);
    let (object, source_period) = loan_period(after);
    if !plain_actor(provider) || !plain_actor(borrower) || period != source_period {
        return false;
    }
    let before = before.join(" ");
    let Some(action) = before
        .strip_prefix(provider)
        .and_then(|s| s.strip_prefix(' '))
    else {
        return false;
    };
    let (verb, indirect) = action.split_once(' ').unwrap_or((action, ""));
    if !matches!(verb, "lend" | "loan") {
        return false;
    }
    if indirect.is_empty() {
        object_and_scope(item, &format!("per {borrower}"), object)
    } else {
        indirect == format!("per {borrower}") && object_and_scope(item, "", object)
    }
}

// Read only a final rate. The earlier "per" may introduce the
// borrower, and "for a week" is a loan duration rather than a rate.
fn loan_period(text: &str) -> (&str, &str) {
    if let Some((rest, last)) = text.rsplit_once(' ') {
        let period = match last {
            "annually" | "yearly" => "year",
            "monthly" => "month",
            "weekly" => "week",
            "daily" => "day",
            "simultaneously" => "simultaneously",
            "year" | "term" | "quarter" | "semester" | "month" | "week" | "day" | "visit"
            | "session" => {
                if let Some(base) = rest
                    .strip_suffix(" per")
                    .or_else(|| rest.strip_suffix(" a"))
                {
                    return (base, last);
                }
                return (text, "");
            }
            _ => return (text, ""),
        };
        return (rest, period);
    }
    (text, "")
}

// A passive progressive can count the workers or the work. Bind the
// number to the adjacent phrase before changing the voice of the verb.
fn progressive(q: &str, source: &str, n: usize) -> bool {
    let Some((object, rest)) = source.split_once(" are being ") else {
        return false;
    };
    let Some((part, agent)) = rest.split_once(" by ") else {
        return false;
    };
    let Some(stem) = part.strip_suffix("ed") else {
        return false;
    };
    if stem.contains(' ') {
        return false;
    }
    let Some((target, request)) = q.split_once(" are ") else {
        return false;
    };
    let Some((left, right)) = request.split_once(&format!("{stem}ing ")) else {
        if n == 0 {
            return object.split_once(' ').is_some_and(|(_, obj)| obj == target)
                && request.strip_suffix(&format!(" {stem}ing")) == Some(agent);
        }
        return false;
    };
    let left = left.trim_end();
    if n == 0 {
        // "Eight prizes are being packed by staff in ..." -> "How
        // many prizes are staff packing in ...?"
        return object.split_once(' ').is_some_and(|(_, obj)| obj == target)
            && plain_actor(left)
            && agent == format!("{left} {right}");
    }
    let Some((number, actor)) = agent.split_once(' ') else {
        return false;
    };
    if !is_number(number) || !left.is_empty() || !plain_actor(target) {
        return false;
    }
    if actor == target {
        return right == object;
    }
    actor
        .strip_prefix(target)
        .and_then(|s| s.strip_prefix(' '))
        .is_some_and(|scope| right == format!("{object} {scope}"))
}
