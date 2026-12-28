//! Normalize conversational forms before extracting the question's subject.
//! Only rewrite the question. All value and assertion checks use the source.

pub(super) fn normalize(question: &str) -> String {
    let text = question.trim_matches(['¿', '?', '？', '.', ' ']);
    let text = text.strip_prefix("please ").unwrap_or(text);
    let text = [
        "could you please tell me ",
        "can you please tell me ",
        "tell me ",
        "could you remind me ",
        "can you remind me ",
        "remind me ",
        "would you mind telling me ",
        "i was wondering ",
        "i need to know ",
        "can you tell me ",
        "could you tell me ",
        "do you know ",
        "i'd like to know ",
        "i want to know ",
    ]
    .into_iter()
    .find_map(|prefix| text.strip_prefix(prefix))
    .filter(|rest| {
        matches!(
            rest.split([' ', '\'', '’']).next(),
            Some("how" | "when" | "what" | "which" | "where" | "who" | "why")
        )
    })
    .unwrap_or(text);
    let mut text = text.replace(" d’", " de ").replace(" d'", " de ");
    for word in ["what", "when", "where", "who", "how"] {
        if let Some(body) = text
            .strip_prefix(word)
            .and_then(|s| s.strip_prefix("'s ").or_else(|| s.strip_prefix("’s ")))
        {
            text = format!("{word} is {body}");
            break;
        }
    }

    for (phrase, equivalent) in [
        (" do i have to ", " must i "),
        (" do i need to ", " must i "),
        (" am i supposed to ", " must i "),
        (" are we supposed to ", " must we "),
        (" am i allowed to ", " can i "),
        (" after i get back ", " after returning "),
    ] {
        if text.contains(phrase) {
            text = text.replace(phrase, equivalent);
        }
    }
    if let Some(item) = text
        .strip_prefix("who covers the cost of ")
        .or_else(|| text.strip_prefix("who covers the cost for "))
    {
        return format!("who pays for {item}");
    }
    if text.starts_with("how often ") {
        text = text
            .replace(" who cannot leave home", " housebound")
            .replace(" who can't leave home", " housebound");
    }
    if let Some(subject) = text.strip_suffix(" need to get into") {
        return format!("{subject} need access to");
    }
    if let Some(schedule) = timetable(&text) {
        return schedule;
    }
    // "How late" requires an endpoint. Keep the day part and every
    // action and participant, including a named actor before the verb.
    if let Some(body) = text.strip_prefix("how late ") {
        if let Some((scope, action)) = body.split_once(" can ") {
            if matches!(
                scope,
                "in the morning" | "in the evening" | "in the afternoon" | "at night"
            ) {
                return format!("when until {action} {scope}");
            }
        }
    }
    if let Some(request) = predicate(&text) {
        return request;
    }
    // Keep any separately named party. In particular, "how much does
    // the supplier pay" must not become an unqualified price question.
    for kind in [
        "how long",
        "how much time",
        "where",
        "how much",
        "when",
        "who",
    ] {
        let Some(body) = text.strip_prefix(kind).and_then(|s| s.strip_prefix(' ')) else {
            continue;
        };
        if let Some(action) = personal_action(body) {
            if let Some(normalized) = rephrase(kind, action) {
                return normalized;
            }
        }
    }
    text
}

/// Resolve the verb before the actor and object are parsed. A phrase
/// such as "bring in" can describe money or motion, depending on the
/// interrogative. Keep these readings out of the general vocabulary.
fn predicate(text: &str) -> Option<String> {
    if let Some(body) = text.strip_prefix("when ") {
        if let Some((action, condition)) = body
            .split_once(" if it's ")
            .or_else(|| body.split_once(" if it’s "))
        {
            if matches!(
                condition,
                "hot" | "cold" | "rainy" | "windy" | "wet" | "dry" | "sunny"
            ) {
                return Some(format!("when {action} in {condition} weather"));
            }
        }
    }
    if let Some(body) = text
        .strip_prefix("what kind of payment ")
        .or_else(|| text.strip_prefix("what type of payment "))
    {
        if let Some(merchant) = body
            .strip_prefix("will ")
            .or_else(|| body.strip_prefix("does "))
            .and_then(|s| s.strip_suffix(" accept"))
        {
            return Some(format!("what payment method does {merchant} accept"));
        }
    }
    if let Some(body) = text.strip_prefix("which ") {
        if let Some((document, item)) = body.split_once(" should i bring to collect ") {
            return Some(format!(
                "which {document} does collection of {item} require"
            ));
        }
    }
    // A requested monetary field needs a stated amount even though the
    // question starts with "what" and ends with the subject.
    if let Some((field, item)) = text
        .strip_prefix("what ")
        .and_then(|body| body.split_once(" do i need for "))
    {
        if matches!(field, "deposit" | "payment" | "fee" | "budget") {
            return Some(format!("how much {field} is required for {item}"));
        }
    }
    if text.starts_with("what time ") || text.starts_with("when ") {
        // Only reinterpret an intransitive "set off". "Set off the
        // alarm" retains its object and does not describe a departure.
        for suffix in [" set off", " set out", " head out"] {
            if let Some(subject) = text.strip_suffix(suffix) {
                return Some(format!("{subject} depart"));
            }
        }
        if let Some((actor, item)) = text.split_once(" give out ") {
            return Some(format!("{actor} distribute {item}"));
        }
    }
    if let Some(body) = text
        .strip_prefix("how many grown-ups ")
        .or_else(|| text.strip_prefix("how many grown ups "))
    {
        return Some(format!("how many adults {body}"));
    }
    for start in [
        "what night ",
        "which night ",
        "on what night ",
        "on which night ",
    ] {
        if let Some(event) = text.strip_prefix(start) {
            // Keep the requested part of the day as a constraint.
            return Some(format!("when night {event}"));
        }
    }
    if let Some(body) = text.strip_prefix("who ") {
        for request in [
            "do i tell about ",
            "should i contact about ",
            "should i notify about ",
        ] {
            if let Some(event) = body.strip_prefix(request) {
                return Some(format!("who should i report {event} to"));
            }
        }
        for (phrase, verb) in [
            ("picks up ", "collects"),
            ("picked up ", "collected"),
            ("checks over ", "inspects"),
            ("checked over ", "inspected"),
            ("hands out ", "distributes"),
            ("signs off on ", "approves"),
            ("gave approval for ", "approved"),
        ] {
            if let Some(object) = body.strip_prefix(phrase) {
                return Some(format!("who {verb} {object}"));
            }
        }
    }
    if let Some(event) = text.strip_prefix("how much did ") {
        if let Some((subject, purpose)) = event.split_once(" bring in for ") {
            return Some(format!("how much did {subject} raise for {purpose}"));
        }
    }
    if let Some(body) = text.strip_prefix("why ") {
        let passive = body
            .strip_prefix("has ")
            .or_else(|| body.strip_prefix("have "))?;
        let (subject, action) = passive.split_once(" been ")?;
        let action = match action {
            "put back" | "put off" => "delayed",
            "called off" => "cancelled",
            _ => action,
        };
        return Some(format!("why was {subject} {action}"));
    }
    if let Some(body) = text.strip_prefix("how many people can sit ") {
        let scope = body.strip_prefix("down ").unwrap_or(body);
        return Some(format!("how many seated people can fit {scope}"));
    }
    if let Some(body) = text.strip_prefix("where ") {
        // Personal "where did I put" asks for the object's location.
        for prefix in ["did i put ", "did we put ", "did i leave ", "did we leave "] {
            if let Some(item) = body.strip_prefix(prefix) {
                return Some(format!("where is {item}"));
            }
        }
        // Keep both the site and the object when a location is fronted.
        if let Some((site, item)) = body.split_once(" can i find ") {
            if site.starts_with("on ") || site.starts_with("in ") || site.starts_with("at ") {
                return Some(format!("where is {item} {site}"));
            }
        }
        for prefix in [
            "can i find ",
            "can i get hold of ",
            "should i look for ",
            "do i look for ",
        ] {
            if let Some(item) = body.strip_prefix(prefix) {
                return Some(format!("where is {item}"));
            }
        }
    }
    None
}

/// "How early can we catch ...?" asks for the first service, not just
/// any departure. Preserve an initial day or date as well as the route.
fn timetable(text: &str) -> Option<String> {
    let (scope, question) = if text.starts_with("on ") {
        let (day, question) = text.split_once(" how ")?;
        (day.trim_end_matches(','), question)
    } else {
        ("", text.strip_prefix("how ")?)
    };
    let (time, rest) = question.split_once(' ')?;
    let order = match time {
        "late" => "last",
        "early" => "first",
        _ => return None,
    };
    let service = personal_action(rest)?.strip_prefix("catch ")?;
    let mut route = service.replace(" out of ", " from ");
    for direction in ["north", "south", "east", "west"] {
        for motion in ["heading", "going", "travelling", "traveling"] {
            route = route.replace(
                &format!(" {motion} {direction} "),
                &format!(" {direction}bound "),
            );
        }
    }
    Some(
        format!("what time is the {order} {route} {scope}")
            .trim_end()
            .to_owned(),
    )
}

fn personal_action(body: &str) -> Option<&str> {
    let (auxiliary, rest) = body.split_once(' ')?;
    if !matches!(
        auxiliary,
        "must" | "do" | "can" | "should" | "will" | "could"
    ) {
        return None;
    }
    let action = rest
        .strip_prefix("i ")
        .or_else(|| rest.strip_prefix("we "))?;
    Some(action.strip_prefix("get to ").unwrap_or(action))
}

fn rephrase(kind: &str, action: &str) -> Option<String> {
    match kind {
        "how long" | "how much time" => {
            let object = action
                .strip_prefix("borrow ")
                .or_else(|| action.strip_prefix("keep a borrowed "))
                .or_else(|| action.strip_prefix("return a borrowed "))
                .or_else(|| {
                    action
                        .strip_prefix("bring a borrowed ")?
                        .strip_suffix(" back")
                })?;
            Some(format!("how long is the loan period for {object}"))
        }
        "where" => {
            if let Some(object) = action.strip_suffix(" when i bring it back") {
                let item = object
                    .strip_prefix("drop off ")
                    .or_else(|| object.strip_prefix("leave "))?;
                return Some(format!("where should i leave returned {item}"));
            }
            if let Some(object) = action.strip_prefix("catch ") {
                return Some(format!("where does {object} depart from"));
            }
            if let Some(verb) = action.strip_prefix("go to ") {
                return Some(format!("where do i {verb}"));
            }
            let (verb, subject) = action.split_once(" if ")?;
            let site = subject.strip_suffix(" is evacuated")?;
            matches!(verb, "go" | "meet" | "gather" | "assemble")
                .then(|| format!("where is the {site} evacuation point"))
        }
        "how much" => {
            let (field, subject) = if let Some(item) = action.strip_prefix("put down to ") {
                ("deposit for", item)
            } else if let Some(event) = action.strip_prefix("pay if i miss ") {
                ("fee for a missed", event)
            } else if let Some(expense) = action.strip_prefix("spend on ") {
                ("allowance for", expense)
            } else {
                let purchase = action
                    .strip_prefix("pay for ")
                    .or_else(|| action.strip_prefix("be charged for "))?;
                ("cost for", purchase)
            };
            Some(format!("how much is the {field} {subject}"))
        }
        "when" => {
            let service = action.strip_prefix("be billed for ")?;
            Some(format!("when is billing for {service}"))
        }
        "who" => {
            let (verb, event) = action.split_once(" if i ")?;
            if !matches!(verb, "tell" | "notify" | "contact" | "inform") {
                return None;
            }
            let (action, subject) = event.split_once(' ')?;
            let condition = match action {
                "lose" => "lost",
                "damage" => "damaged",
                "break" => "broken",
                _ => return None,
            };
            Some(format!("who should i report a {condition} {subject} to"))
        }
        _ => None,
    }
}
