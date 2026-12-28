//! Personal earnings, employment and workplace assessments.
use super::{pattern, LazyLock, Regex, DATE, NAME, PERSON, ROLE, WORD};

const COUNT: &str = r"(?:[0-9]+|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve)";

const BENEFIT: &str = concat!(
    r"(?:(?-i:PIP|DLA|ESA|JSA|SSI|SSDI|SNAP)|",
    r"(?:carer['’]?s|attendance|jobseeker['’]?s|disability(?: living)?|employment and support) allowance|",
    r"personal independence payment|universal credit|pension credit|income support|",
    r"(?:housing|child|disability|unemployment|sickness) benefits?|",
    r"(?:state|disability) pension|social security(?: disability insurance)?)"
);

const RECEIPT: &str = concat!(
    r"(?:(?:awarded|granted|approved) (?:me|him|her|them|my|his|their|your)(?: for)?|",
    r"(?:i|he|she|they|like (?:me|him|her|them) who) (?:now |currently )?(?:receive[sd]?|claim[sd]?)|",
    r"(?:i am|he is|she is|they are|i was|(?:he|she) was|i['’]m|(?:he|she)['’]s|they['’]re) ",
    r"(?:now |currently )?(?:receiving|getting|claiming|awarded|granted))"
);

// Currency and a personal financial statement must both be present. Ordinary
// prices, job adverts and the size of an employer's payroll stay visible.
fn compensation(text: &str, emit: &mut impl FnMut(usize, usize, &'static str)) {
    static PAY: LazyLock<Vec<Regex>> = LazyLock::new(|| {
        let owner = format!(r"(?:my|his|her|your|their|{PERSON}['’]s)");
        let pay = concat!(
            r"(?:(?:annual|yearly|monthly|weekly|hourly|base|gross|net|current|new|starting|take[ -]home|taxable|personal|basic) ){0,3}",
            r"(?:salary|wages?|pay|income|compensation|bonus|earnings|pension)"
        );
        let change = concat!(
            r"(?:(?:is|was|went|has gone) (?:up|down) to|(?:is|was)(?: now| currently)?|(?:should|will) be|of|at|as|stands? at|totals?|amounts? to|came to|comes to|",
            r"(?:was |has |has been )?(?:rose|risen|raised|increased|dropped|fell|cut|reduced|changed) to)"
        );
        let balance = concat!(
            r"(?:(?:personal|outstanding|remaining|current|monthly|total|unpaid) ){0,2}",
            r"(?:debt|savings|rent|mortgage|loan|overdraft|credit card|(?:bank |current |checking |savings )?account)",
            r"(?: repayment| payment| balance| arrears| limit| debt)?"
        );
        let number =
            r"(?:[0-9]{1,3}(?:[,.\p{Zs}][0-9]{3})+|[0-9]+)(?:[.,][0-9]{1,2})?(?:[ \t]?[km])?";
        let code = r"(?:usd|eur|gbp|aud|cad|nzd|chf|inr|jpy|sgd|zar)";
        let amount = format!(
            r"(?:(?:\p{{Sc}}|{code})[ \t]*{number}|{number} (?:{code}|dollars?|euros?|pounds?|rupees?))"
        );
        let personal =
            format!(r"{owner} (?:{pay}|{balance}|{BENEFIT})(?:(?:,? which)? {change})?[ :=]+");
        let creditor = r"(?:(?:the|my|his|her|their) (?:bank|credit union|lender|landlord|mortgage company|creditor)|(?-i:\p{Lu}[\p{L}’'-]+(?: \p{Lu}[\p{L}’'-]+){0,3}))";
        let statement = format!(
            r"(?:i|he|she|they|{PERSON}) (?:currently |now |still )?(?:earn(?:s|ed)?|(?:am|is|are|was|were) paid|takes? home|owe(?:s|d)?(?: {creditor})?|borrowed|saved up) (?:an? {pay} of )?"
        );
        let progressive = format!(
            r"(?:(?:i|he|she|they|{PERSON}) (?:am|is|are|was|were)|i['’]m|(?:he|she)['’]s|they['’]re) (?:currently |now |still )?(?:earning|taking home) "
        );
        let perfect = r"(?:i|he|she|they)(?: have| has| had|['’]ve|['’]s|['’]d) been (?:earning|taking home|paid)";
        let period = r"(?:a|an|per|every|each) (?:hour|day|week|fortnight|month|year)";
        let behind = format!(r"{COUNT} (?:days?|weeks?|months?|years?) (?:behind|in arrears)");
        let liability = format!(r"{owner} (?:rent|mortgage|loan|repayments?)");
        // The currency can precede the cue. Require a personal account or
        // debt after it so unrelated prices and public budgets stay visible.
        let account = r"(?:(?:bank|checking|savings|current|personal|joint) )?account";
        vec![
            pattern(&format!(r"{perfect} ({amount}(?: {period})?)\b")),
            // "Get" can be a refund or price. Require a recurring payment.
            pattern(&format!(r"(?:i|he|she|they) (?:now |currently )?(?:gets?|makes?|receives?) ({amount} {period})\b")),
            pattern(&format!(r"(?:{personal}|{statement}|{progressive}|{RECEIPT} {BENEFIT} (?:of |at )?)({amount})\b")),
            pattern(&format!(r"{liability}[^.!?;\r\n]{{0,60}} (?:i am|i['’]m|he is|she is|(?:he|she)['’]s|they are|they['’]re) ({behind})\b")),
            pattern(&format!(r"({behind}) (?:on|with) {liability}\b")),
            // "We" can refer to an organization. Require a household debt.
            pattern(&format!(r"we (?:still |currently |now )?(?:owe|owed|have) ({amount}) (?:left |outstanding )?on our (?:mortgage|home loan|car loan|student loans?|joint credit card)\b")),
            Regex::new(&format!(r"(?i)(?:^|[^\w.,])({amount}) (?:(?:left |remaining |available )?in {owner} {account}|(?:left|remaining|owed|outstanding|due) on {owner} (?:loan|mortgage|credit card))\b")).unwrap(),
        ]
    });
    for found in PAY.iter().flat_map(|rule| rule.captures_iter(text)) {
        let value = found.get(1).unwrap();
        emit(value.start(), value.end(), "financial");
    }
}

// A worker ID can head a short assignment block. Only continue through
// explicitly marked bullets, never through arbitrary following lines.
fn assignment_block(rest: &str) -> Option<(usize, usize)> {
    static HEADING: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(concat!(
            r"(?i)^(?:[.,:]?[ \t]+|[ \t]*\r?\n[ \t]*)",
            r"(?:has (?:the following|{count}|[0-9]+) |(?:your|their|his|her|this (?:week|month|shift)['’]s) )?",
            r"(?:(?:assigned|daily|morning|evening|night|shift|weekly) )?",
            r"(?:duties|tasks|responsibilities|assignments|jobs)(?: today| tomorrow| this (?:week|month|shift))?",
            r"(?:[ \t]*:[ \t]*| (?:are|include|involve)(?: to)? )"
        ),count=COUNT)).unwrap()
    });
    static BULLETS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(?:\r?\n[ \t]*(?:[-*•]|[0-9]+[.)]) +[^\r\n]+)+").unwrap());
    static END: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)[.!?:|\r\n]|,? (?:while|but|however|whereas)\b").unwrap()
    });
    let head = HEADING.find(rest)?;
    let tail = &rest[head.end()..];
    let block = if let Some(bullets) = BULLETS.find(tail) {
        bullets.as_str()
    } else {
        let first = &tail[..END.find(tail).map_or(tail.len(), |m| m.start())];
        // A semicolon can also introduce a separate public clause.
        if first.contains(';') && (!head.as_str().contains(':') || first.matches(';').count() < 2) {
            return None;
        }
        first
    };
    let value = block.trim();
    if value.len() > 256
        || !value.chars().any(char::is_alphabetic)
        || value.starts_with(['[', '_', '<'])
    {
        return None;
    }
    let start = head.end() + block.len() - block.trim_start().len();
    Some((start, start + value.len()))
}

// A list of duties attached to a specific person can be only partly
// recognized by the span model. Bind the list to the worker, never to an
// impersonal job description, a department or equipment.
fn assignments(text: &str, emit: &mut impl FnMut(usize, usize, &'static str)) {
    const WORKER: &str = r"(?:employee|staff member|contractor|worker|technician|colleague)";
    const LIST: &str = r"(?:(?:job|assigned|regular|daily|main|primary) )?(?:duties|tasks|responsibilities|assignments)";
    static ACTOR: LazyLock<Regex> = LazyLock::new(|| {
        pattern(&format!(
            concat!(
                r"(?:(?P<role>(?:{person}['’]s|my|his|her|their) (?:occupation|job|role))",
                r"|(?:(?:our|my|the) )?(?:{worker}|staff|personnel|payroll)(?: (?:with|under|on))?",
                r"(?: (?:staff|personnel|payroll|badge|employee))?",
                r"(?: (?:id|no\.?|number|code|badge|record))?[ \t:#]+",
                r"(?P<id>(?:[a-z]+[._/‐‑-])*[a-z]*[0-9][a-z0-9]*(?:[._/‐‑-][a-z0-9]+)*)",
                r"|(?:our|my|the) (?:(?:new|returning|current|weekend|temporary|former) {worker}",
                r"|{worker} (?:we|i) hired(?: yesterday| recently)?)",
                r"|(?P<owner>my|his|her|their))\b"
            ),
            person = PERSON,
            worker = WORKER
        ))
    });
    static DUTIES: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(
            r"(?i)^(?:['’]s)?(?:[,|:]?[ \t]+|[ \t]*[|–—-][ \t]*| has (?:{COUNT}|[0-9]+) )(?:the )?{LIST}(?: (?:are|were|include|included|involve|involved|consist of)(?: to)? |(?: (?:this|next) (?:week|month|shift))?[ \t]*:[ \t]*)"
        )).unwrap()
    });
    static ACTION: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i)^ (?:now |also )?",
            r"(?:(?:is|was|will be|has been) (?:now |also )?",
            r"(?:responsible for|accountable for|in charge of|tasked with|assigned(?: to)?|given|expected to)",
            r"|handles|manages|oversees|covers|takes care of|looks after|has agreed to",
            r"|(?:takes|took|has taken) (?:on|over)",
            r"|will (?:handle|manage|oversee|cover|do|be doing|look after)",
            r"|has (?:sole |full )?responsibility for) "
        )).unwrap()
    });
    static DESCRIPTION: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^ (?:involves|entails|includes) ").unwrap());
    static STOP: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)[.!?;:\r\n|]|,? (?:but|while|although|whereas|however|according to|starting on|effective from)\b| (?:and|or) (?:he|she|they|we|it|i)\b").unwrap()
    });
    static REVERSE: LazyLock<Regex> = LazyLock::new(|| {
        pattern(&format!(
            r"(?:assign(?:ed)?|allocated?|give|gave) (?:the )?([^.!?;:\r\n|]+ {LIST}) to $"
        ))
    });
    static POSSESSIVE: LazyLock<Regex> =
        LazyLock::new(|| pattern(&format!(r"{LIST} (?:for|of|assigned to) $")));
    // A coordinated list can describe the work entirely with verbs,
    // without a duty label. Require two active predicates and a worker ID.
    static ACTIONS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^ [a-z]{3,}s [^.!?;:\r\n|]+, (?:and )?[a-z]{3,}s ").unwrap()
    });
    static REQUEST: LazyLock<Regex> = LazyLock::new(|| {
        pattern(r"(?:rely on|count on|asked|ask|told|instructed|assigned|need) $")
    });
    // A directive or a labelled assignment immediately after a worker ID
    // binds the task to that worker, even in the next sentence.
    static DIRECT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i)^(?:[ \t|,:]+(?:task|assignment|duty|job)[ \t]*:[ \t]*",
            r"|[.:,;]? +your (?:job|task|assignment|duty)(?: today| tomorrow| this (?:week|shift))? is to ",
            r"|[,:] +please (?:schedule |arrange )?| (?:has been|was|is) assigned | down to )"
        )).unwrap()
    });
    static WORK: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i)^(?: (?:will|must) (?:reconcile|supervise|inspect|review|prepare|check|",
            r"manage|audit|submit|deliver|update|clean|test|repair|complete|verify|process) ",
            r"| (?:is|was) (?:covering|managing|supervising|reviewing|preparing|checking|testing|inspecting) )"
        )).unwrap()
    });
    static STATUS: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r"^(?:completed?|finished|pending|unknown|still|not|subject to|listed|described|being|an? |unspecified|unchanged)\b",
        )
    });
    for cap in ACTOR.captures_iter(text) {
        let actor = cap.get(0).unwrap();
        let id = cap.name("id");
        let rest = &text[actor.end()..];
        let rest = &rest[..rest.floor_char_boundary(384.min(rest.len()))];
        let start = text.floor_char_boundary(actor.start().saturating_sub(288));
        let before = &text[start..actor.start()];
        if let Some(code) = id {
            if let Some((a, b)) = assignment_block(rest) {
                emit(code.start(), code.end(), "custom");
                emit(actor.end() + a, actor.end() + b, "custom");
                continue;
            }
            let lower = rest.to_ascii_lowercase();
            // "handles bookings, calls and travel" has one predicate.
            // A second verb needs its own object before the conjunction.
            let coordinated = ACTIONS.find(&lower).is_some_and(|m| {
                !matches!(
                    lower[m.end()..].split_whitespace().next(),
                    None | Some("and" | "or")
                )
            });
            let prefix = if coordinated {
                Some(1)
            } else if let Some(m) = DIRECT.find(rest) {
                let tail = &rest[m.end()..];
                if lower[..m.end()].ends_with(" assigned ") && !tail.starts_with("the ") {
                    None
                } else {
                    Some(m.end())
                }
            } else if WORK.is_match(rest) {
                rest[1..].find(' ').map(|pos| pos + 2)
            } else if lower.starts_with(" take ")
                && ["could ", "can ", "would ", "will "]
                    .iter()
                    .any(|x| before.to_ascii_lowercase().ends_with(x))
            {
                Some(" take ".len())
            } else {
                None
            };
            if let Some(offset) = prefix {
                let tail = &rest[offset..];
                let value = tail[..STOP.find(tail).map_or(tail.len(), |m| m.start())].trim_end();
                if value.len() <= 256
                    && value.split_whitespace().count() >= 2
                    && value.starts_with(char::is_alphabetic)
                {
                    emit(code.start(), code.end(), "custom");
                    let start = actor.end() + offset;
                    emit(start, start + value.len(), "custom");
                }
                continue;
            }
            if let Some(task) = REVERSE.captures(before).and_then(|c| c.get(1)) {
                emit(start + task.start(), start + task.end(), "custom");
                emit(code.start(), code.end(), "custom");
                continue;
            }
        }
        let mut require_duty_noun = false;
        let suffix = if cap.name("role").is_some() {
            let Some(head) = DESCRIPTION.find(rest) else {
                continue;
            };
            &rest[head.end()..]
        } else if let Some(head) = DUTIES.find(rest) {
            &rest[head.end()..]
        } else if cap.name("owner").is_some() {
            continue;
        } else if let Some(verb) = ACTION.find(rest) {
            &rest[verb.end()..]
        } else if id.is_some() {
            // Indirect assignments need an explicit worker ID and either a
            // request, a duty noun or a list of coordinated actions.
            let lower = rest.to_ascii_lowercase();
            let context = before.to_ascii_lowercase();
            if POSSESSIVE.is_match(before) {
                let Some(head) = [" are ", " include ", " involve ", " consist of "]
                    .into_iter()
                    .find(|s| lower.starts_with(s))
                else {
                    continue;
                };
                &rest[head.len()..]
            } else if context.ends_with("put ") && lower.starts_with(" in charge of ") {
                &rest[" in charge of ".len()..]
            } else if REQUEST.is_match(before) && lower.starts_with(" to ") {
                &rest[" to ".len()..]
            } else if context.ends_with("allocated to ") && lower.starts_with(" consists of ") {
                &rest[" consists of ".len()..]
            } else if let Some(prefix) = [" will ", " must "]
                .into_iter()
                .find(|s| lower.starts_with(s))
            {
                let clause = &lower[..STOP.find(&lower).map_or(lower.len(), |m| m.start())];
                if !clause.contains(" and ")
                    || (!clause.contains(',')
                        && (!prefix.contains("must") || clause.split_whitespace().count() < 6))
                {
                    continue;
                }
                &rest[prefix.len()..]
            } else if let Some(prefix) = [
                " is on ",
                " was on ",
                " has ",
                " came on board with ",
                " the ",
            ]
            .into_iter()
            .find(|s| lower.starts_with(s))
            {
                require_duty_noun = true;
                &rest[prefix.len()..]
            } else {
                continue;
            }
        } else {
            continue;
        };
        let suffix = suffix
            .strip_prefix("all the ")
            .or_else(|| suffix.strip_prefix("all "))
            .or_else(|| suffix.strip_prefix("the "))
            .unwrap_or(suffix);
        let value = suffix[..STOP.find(suffix).map_or(suffix.len(), |m| m.start())].trim_end();
        if value.len() > 256 || !value.chars().any(char::is_alphabetic) || STATUS.is_match(value) {
            continue;
        }
        if require_duty_noun
            && !matches!(
                value.split_whitespace().last(),
                Some("duties" | "tasks" | "responsibilities" | "assignments")
            )
        {
            continue;
        }
        if let Some(code) = id {
            emit(code.start(), code.end(), "custom");
        }
        let start = actor.end() + rest.len() - suffix.len();
        emit(start, start + value.len(), "custom");
    }
}

// An organization needs both a personal relationship and a proper name.
// Capture a following role separately so the connecting words stay visible.
pub(super) fn scan(text: &str, emit: &mut impl FnMut(usize, usize, &'static str)) {
    // An attributed complaint or testimony can identify the worker even
    // when the second mention omits their name.
    static TESTIMONY: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r"(?:the|our) (operator|technician|driver|employee|contractor|supervisor|manager|worker|assistant|clerk|nurse|officer)['’]s (?:personal )?(?:experiences?|testimony|complaint|statement) (?:was|were|has been|have been) (?:documented|recorded|reported|submitted)\b",
        )
    });
    for cap in TESTIMONY.captures_iter(text) {
        let role = cap.get(1).unwrap();
        emit(role.start(), role.end(), "custom");
    }
    static ARRANGEMENT: LazyLock<Regex> = LazyLock::new(|| {
        pattern(&format!(
            r"(?:i|he|she|they|{PERSON}) (?:am|is|are|was|were) (?:currently )?(?:employed|working) in an? (remote|hybrid|on[ -]?site|part[ -]?time|full[ -]?time) (?:position|role|job)\b"
        ))
    });
    for cap in ARRANGEMENT.captures_iter(text) {
        let v = cap.get(1).unwrap();
        emit(v.start(), v.end(), "custom");
    }
    assignments(text, emit);
    compensation(text, emit);
    benefits(text, emit);
    static WORK: LazyLock<Vec<Regex>> = LazyLock::new(|| {
        let subject = format!(r"(?:i|he|she|they|{PERSON})");
        let owner = format!(r"(?:my|his|her|their|your|{PERSON}['’]s)");
        let copula = format!(
            r"(?:{subject} (?:am|is|are|was|were|have been|has been)|i['’]m|(?:he|she)['’]s|they['’]re)"
        );
        let company = r"(?-i:\p{Lu}[\p{L}\p{M}0-9'’.-]*[\p{L}0-9])";
        let leave = r"(?:maternity|paternity|parental|disability|medical|sick|compassionate|bereavement|family|carer['’]?s) leave";
        let organization = format!(r"{company}(?: (?:of |and |& )?{company}){{0,4}}");
        let relation = format!(
            r"(?:{subject} (?:currently )?(?:works?|worked|(?:will )?(?:starts?|started|begins?|began) work(?:ing)?) (?:for|at)|{copula} (?:currently )?(?:employed by|working for)|{owner} (?:current |former )?(?:employer|(?:trade |labou?r )?union(?: membership)?) (?:is|was)(?: with)?)"
        );
        let when = r"(?: (?:today|tomorrow|yesterday|(?:this|last|next) (?:week|month|year|monday|tuesday|wednesday|thursday|friday|saturday|sunday)))?";
        let started = format!(
            r"(?:{subject}(?: (?:have|has)|['’]ve|['’]s)? (?:just |recently )?(?:accepted|taken|took|started|landed|got) an? (?:new )?(?:job|role|position)|{copula} (?:hired|recruited))"
        );
        let review = format!(
            r"{owner} (?:annual |last |latest )?(?:(?:performance|employee|staff) (?:review|appraisal|evaluation|rating)|appraisal)"
        );
        let rating = concat!(
            r"(?:below|above|meets?|met|exceeds?|exceeded|falls? short of|does not meet) (?:all )?expectations|",
            r"needs improvement|unsatisfactory|satisfactory|outstanding|excellent|poor|",
            r"[0-9](?: out of |/)[0-9]"
        );
        vec![
            pattern(&format!(
                r"(?:{copula} (?:taking|on|starting)|{subject} (?:took|will take)|{owner}) ({leave})\b(?: (?:from|on|starts? on) ({DATE})\b(?: (?:to|through|until) ({DATE})\b)?)?"
            )),
            pattern(&format!(
                r"{subject}(?: have| has|['’]ve|['’]s)? (?:been working|worked) as (?:an? )?((?:{WORD} ){{0,4}}?{ROLE}) for ({COUNT} (?:months?|years?))\b"
            )),
            pattern(&format!(
                r"{subject} (?:recently |just )?became an? ((?:{WORD} ){{0,4}}?{ROLE})\b"
            )),
            pattern(&format!(
                r"{owner} (?:volunteer|employee|staff|membership) (?:card|badge|pass|id) (?:from|for|with) (?:the )?({organization})\b"
            )),
            pattern(&format!(
                r"({organization}) (?:recently |just )?(laid (?:me|him|her|them) off|made (?:me|him|her|them) redundant)\b"
            )),
            pattern(
                r"(?:put|placed|added) (?:me|him|her|them) (?:on|to) (?:the |an? )?(redundancy list|probation|performance improvement plan)\b",
            ),
            pattern(&format!(
                r"{started} as (?:an? )?((?:{WORD} ){{0,4}}?{ROLE})\b(?: (?:at|with|for) (?:the )?({organization})\b)?"
            )),
            pattern(&format!(
                r"{relation} (?:the )?({organization})\b(?:{when} as an? ((?:{WORD} ){{0,4}}?{ROLE})\b)?"
            )),
            pattern(&format!(
                r"{owner} (?:line |direct |current |former )?(?:manager|supervisor|boss|team lead) (?:is|was) (?P<person>{NAME}(?: {NAME}){{1,3}}) (?:at|from|with) (?:the )?({organization})\b"
            )),
            pattern(&format!(
                r"(?:{copula} a member of|{subject} (?:joined|belongs? to)) (?:the )?((?:{company} ){{1,5}}(?:union|guild|federation|trade union))\b"
            )),
            pattern(&format!(
                r"{copula} (?:recently |just )?((?:being )?(?:made redundant|dismissed|fired|laid off){when}|on (?:probation|a performance improvement plan))\b(?: (?:by|from) ({company} (?:{organization}))\b)?"
            )),
            pattern(&format!(
                r#"(?:{review} (?:was|is|said|rated (?:me|him|her|them)(?: as)?)|{owner} (?:manager|supervisor) rated (?:me|him|her|them)(?: as)?) ["“']?({rating})\b"#
            )),
        ]
    });
    for rule in WORK.iter() {
        for found in rule.captures_iter(text) {
            for (i, value) in found.iter().enumerate().skip(1) {
                if let Some(value) = value {
                    let kind = if i == 1 && found.name("person").is_some() {
                        "person"
                    } else {
                        "custom"
                    };
                    emit(value.start(), value.end(), kind);
                }
            }
        }
    }
}

// Limit assistance claims to explicit receipt, personal claims or an award.
// A discussion of eligibility, application forms or a public rate is not
// evidence of a person's claim.
fn benefits(text: &str, emit: &mut impl FnMut(usize, usize, &'static str)) {
    static AWARD: LazyLock<Vec<Regex>> = LazyLock::new(|| {
        let owner = format!(r"(?:my|his|her|their|your|{PERSON}['’]s)");
        let refusal = r"(?:refused|denied|rejected|suspended|stopped|declined|turned down)";
        let rate = r"(?:standard|enhanced|higher|lower|basic|full|reduced)(?: daily living| mobility| care)? rate";
        vec![
            pattern(&format!(
                r"(?:{RECEIPT}|{owner}) ({BENEFIT})(?: at (?:the )?({rate}))?\b(?:$|[.,;?!]| (?:of|to|are|and|but|because|since|for|from|until|last|this|today|yesterday|now|while|every|after)\b)"
            )),
            pattern(&format!(
                r"{owner} ({BENEFIT})(?: (?:claim|application|appeal|payments?))? (?:was|is|has been|got) ({refusal}|approved|awarded|granted)\b"
            )),
            pattern(&format!(r"({refusal}) {owner} ({BENEFIT})\b")),
        ]
    });
    for found in AWARD.iter().flat_map(|rule| rule.captures_iter(text)) {
        for value in found.iter().skip(1).flatten() {
            emit(value.start(), value.end(), "custom");
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn personal_work_and_finances() {
        for (text, expected) in [
            (
                "He's been working as a care assistant for eight months.",
                vec!["care assistant", "eight months"],
            ),
            (
                "She is on medical leave from 3rd Jun to 7 July.",
                vec!["medical leave", "3rd Jun", "7 July"],
            ),
            (
                "I get €520 each week for the night shift.",
                vec!["€520 each week"],
            ),
            (
                "His base salary, which was GBP 45,530, is under review.",
                vec!["GBP 45,530"],
            ),
            (
                "She’s been paid £235 a week since July.",
                vec!["£235 a week"],
            ),
            (
                "I'm three weeks behind on my rent.",
                vec!["three weeks behind"],
            ),
            (
                "My mortgage is £790 and I am six months in arrears.",
                vec!["£790", "six months in arrears"],
            ),
            (
                "Maple Print Works made him redundant.",
                vec!["Maple Print Works", "made him redundant"],
            ),
            (
                "They placed her on the redundancy list.",
                vec!["redundancy list"],
            ),
            (
                "She became a library assistant in March.",
                vec!["library assistant"],
            ),
            (
                "His membership card from the Pine Valley Guild expired.",
                vec!["Pine Valley Guild"],
            ),
            (
                "I was granted attendance allowance of £285.",
                vec!["£285", "attendance allowance"],
            ),
            (
                "Her SSI application has been denied.",
                vec!["SSI", "denied"],
            ),
            (
                "They approved his disability allowance yesterday.",
                vec!["disability allowance"],
            ),
            (
                "We're waiting for his child benefit to arrive.",
                vec!["child benefit"],
            ),
            (
                "Residents like her who receive income support are eligible.",
                vec!["income support"],
            ),
            (
                "I work for Rose & Co as a chemical engineer.",
                vec!["Rose & Co", "chemical engineer"],
            ),
            (
                "She belongs to the Delta Workers Union.",
                vec!["Delta Workers Union"],
            ),
            (
                "My trade union membership is with Central Staff Association.",
                vec!["Central Staff Association"],
            ),
            (
                "Her annual appraisal rated her as above expectations.",
                vec!["above expectations"],
            ),
            ("My performance rating was 4 out of 5.", vec!["4 out of 5"]),
            (
                "I’m being made redundant in June.",
                vec!["being made redundant"],
            ),
            ("My annual salary is now €55,000.", vec!["€55,000"]),
            ("He still owes $830 on his card.", vec!["$830"]),
            (
                "She owes her lender €21,895 on the mortgage.",
                vec!["€21,895"],
            ),
            ("I owe Green River Bank £340.", vec!["£340"]),
            ("She's currently earning €2,750 a month.", vec!["€2,750"]),
            ("There is $700 remaining on her loan.", vec!["$700"]),
            (
                "He’s taken a position as a head chef with Green Leaf Catering.",
                vec!["head chef", "Green Leaf Catering"],
            ),
            (
                "I was laid off last week by Green Leaf Catering.",
                vec!["laid off last week", "Green Leaf Catering"],
            ),
            (
                "They granted her DLA at the higher mobility rate.",
                vec!["DLA", "higher mobility rate"],
            ),
            (
                "He’s receiving Housing Benefit and needs support.",
                vec!["Housing Benefit"],
            ),
            (
                "I am getting Carer’s Allowance this month.",
                vec!["Carer’s Allowance"],
            ),
            ("We now owe $230,000 on our home loan.", vec!["$230,000"]),
            (
                "His checking account balance is down to €7.62 today.",
                vec!["€7.62"],
            ),
            (
                "I begin work at Green River next month as a design engineer.",
                vec!["Green River", "design engineer"],
            ),
            (
                "Her supervisor was Élodie Bell from North Star Engineering.",
                vec!["Élodie Bell", "North Star Engineering"],
            ),
            (
                "I have $450.37 remaining in my savings account.",
                vec!["$450.37"],
            ),
            ("There is £940 due on his loan.", vec!["£940"]),
            (
                "My take-home pay went up to £2,385 per month.",
                vec!["£2,385"],
            ),
            (
                "Her outstanding mortgage balance is €90,000.",
                vec!["€90,000"],
            ),
        ] {
            let mut found = Vec::new();
            super::scan(text, &mut |a, b, _| found.push(&text[a..b]));
            assert_eq!(found, expected, "{text}");
        }
    }

    #[test]
    fn personal_assignments_keep_the_entire_list_private() {
        for (text, expected) in [
            ("Employee number R-720 is responsible for all milling, inspection, and packing duties. See the guide.", vec!["R-720", "milling, inspection, and packing duties"]),
            ("Her tasks include sorting and dispatch, while we cover the desk.", vec!["sorting and dispatch"]),
            ("Contractor 3517 handles scheduling, calls and travel; office hours vary.", vec!["3517","scheduling, calls and travel"]),
            ("The worker with badge no. AC-83 looks after filing and dispatch.", vec!["AC-83", "filing and dispatch"]),
            ("Assign the evening sorting tasks to staff #R5.", vec!["evening sorting tasks", "R5"]),
            ("My role involves washing, drying, and packing.", vec!["washing, drying, and packing"]),
            ("The employee is responsible for company policies.", vec![]),
            ("Her tasks are completed by Friday.", vec![]),
            ("Employee H42 checks invoices, logs payments and sends notices.", vec!["H42", "checks invoices, logs payments and sends notices"]),
            ("The tasks of employee 789 include reviewing receipts.", vec!["789", "reviewing receipts"]),
            ("Worker 789 — tasks: arrange furniture, assemble shelving.", vec!["789", "arrange furniture, assemble shelving"]),
            ("Tasks for worker 987 are printing badges and staffing reception.", vec!["987", "printing badges and staffing reception"]),
            ("Staff ID R45. Assigned tasks:\n- Clean tools\n- Fill forms\nPublic notices follow.", vec!["R45", "- Clean tools\n- Fill forms"]),
            ("Staff ID R45. Assigned tasks: [enter tasks here]", vec![]),
            ("Worker X-45 will prepare the daily statements.", vec!["X-45", "prepare the daily statements"]),
            ("Staff ID 5676. Your task this shift is to monitor the assembly line.", vec!["5676", "monitor the assembly line"]),
            ("Employee ID AQ339 will be visible on the invoice.", vec![]),
            ("The successful candidate will be responsible for all sales duties.", vec![]),
            ("The staff handbook is responsible for explaining our duties.", vec![]),
            ("The machine is responsible for all lifting tasks.", vec![]),
            ("Our team's tasks include safety checks and keeping records.", vec![]),
        ] {
            let mut hits = Vec::new();
            super::assignments(text, &mut |a, b, _| hits.push(&text[a..b]));
            assert_eq!(hits, expected, "{text}");
        }
    }

    #[test]
    fn public_work_information() {
        for text in [
            "I get £20 off the ticket with a voucher.",
            "The announcement put the redundancy list on the agenda.",
            "I am two weeks behind on my reading.",
            "The guide to applying for disability allowance was updated.",
            "My PIP calculator had a rounding error.",
            "The parental leave policy changes on 1 August.",
            "The pay rate for new hires went up to £26,500.",
            "Our income reached £40,000 this month.",
            "Summit’s annual earnings were $4 million.",
            "My company exceeded expectations in sales.",
            "Her review was excellent and appeared in the newspaper.",
            "The report described last quarter’s performance as excellent.",
            "The union membership meeting is with Central Staff Association.",
            "I work for a small team.",
            "We still owe £600 on our conference booking.",
            "I start work at 9 am tomorrow.",
            "My manager is speaking at Central Library.",
            "The leaflet describes PIP at the standard rate.",
            "I am getting Housing Benefit information from the library.",
            "The council awarded the club a community grant.",
            "I'm looking for advice on Carer's Allowance.",
            "I receive Social Security newsletters.",
            "The job advert lists a head chef vacancy with Green Leaf Catering.",
            "The company is earning €2,750 in interest.",
            "The new server was made redundant.",
            "Only $95 left in the public account.",
            "There is £300 left in our workshop budget.",
            "I saw a €35 fee on my credit card.",
        ] {
            super::scan(text, &mut |_, _, _| panic!("masked {text}"));
        }
    }
}
