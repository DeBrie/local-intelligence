//! Work assigned to a named individual, including volunteer rosters.
//! A timetable, a job advert or two capitalized words alone are insufficient.
use super::{pattern, LazyLock, Regex, NAME, WORD};

fn personal(name: &str) -> bool {
    static LABEL: LazyLock<Regex> = LazyLock::new(|| {
        pattern(concat!(
            r"(?:the|our|all|your|new|first|last|full|staff|crew|team|group|office|",
            r"station|service|department|committee|council|school|company|university|",
            r"volunteers?|tasks?|duties|shifts?|schedule|rota|roster|list|checklist|",
            r"date|time|name|address|email|telephone|contact|number|password|id|party|description|priority|frequency|status)\b"
        ))
    });
    !LABEL.is_match(name)
}

// Keep the surrounding instructions and list separators readable. For an
// enumeration, only split multi-word items so short noun phrases stay intact.
fn tasks(value: &str, start: usize, emit: &mut impl FnMut(usize, usize, &'static str)) {
    static JOIN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r", (?:and )?| and ").unwrap());
    let mut offset = 0;
    for join in JOIN.find_iter(value) {
        if value[offset..join.start()].contains(' ') && value[join.end()..].contains(' ') {
            emit(start + offset, start + join.start(), "custom");
            offset = join.end();
        }
    }
    emit(start + offset, start + value.len(), "custom");
}

pub(super) fn scan(text: &str, emit: &mut impl FnMut(usize, usize, &'static str)) {
    static NAMES: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"{NAME} {NAME}\b")));
    static CONTEXT: LazyLock<Regex> = LazyLock::new(|| {
        pattern(concat!(
            r"(?:rota|roster|assignments?|duties|handover|task list|work queue|",
            r"(?:work|maintenance|job|task|shift|service) (?:queue|schedule|board|plan)|",
            r"action(?:s| items?| points?| from)?|(?:team|we|staff) (?:agreed|decided))\b"
        ))
    });
    static ENTRY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(?: (?:will|would|must|to|is to) |[ \t]*[:|–—-][ \t]*)").unwrap()
    });
    static DIRECT: LazyLock<Vec<(Regex, Regex)>> = LazyLock::new(|| {
        [
            (
                r"(?:ask|asked|instructed|told|assigned|need|rely on|count on) $",
                r"^ to ",
            ),
            (r"please have $", r"^ "),
            (
                r"(?:put|signed|sign) $",
                r"^ (?:down for|up for|in charge of) ",
            ),
            (
                r"(?:tasks?|list|duties|assignments?) for $",
                r"^(?: (?:is|are)(?: \w+)?)?[:–—] *",
            ),
            (
                r"(?:assigned|allocated|delegated) to[: ]+\z",
                r"^[ \t]*[|:–—-][ \t]*",
            ),
        ]
        .map(|(before, after)| {
            (
                pattern(before),
                Regex::new(&format!("(?i){after}")).unwrap(),
            )
        })
        .into()
    });
    static REVERSE: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r"(?:responsibility for ([^.!?;:\r\n|•]+?) (?:rests|sits|lies) with |(?:person|worker|volunteer|employee) assigned to ([^.!?;:\r\n|•]+?) (?:is|was) )$",
        )
    });
    static STOP: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(
            r"(?i)[.!?;:\r\n|•]|,? (?:but|while|whereas|although|however)\b|,? (?:and|or|before|after|when) (?:he|she|we|they|i|it|{NAME} {NAME} (?:will|would|must|to))\b"
        )).unwrap()
    });
    static TASK: LazyLock<Regex> =
        LazyLock::new(|| pattern(&format!(r"^{WORD} (?:the |an? )?{WORD}\b")));

    for name in NAMES.find_iter(text) {
        if !personal(name.as_str()) {
            continue;
        }
        // Bound context and task length even in a large unpunctuated document.
        let start = text.floor_char_boundary(name.start().saturating_sub(240));
        let before = &text[start..name.start()];
        let after = &text[name.end()..text.floor_char_boundary((name.end() + 320).min(text.len()))];
        let (task, offset) = if let Some(found) = REVERSE.captures(before) {
            let matched = found.get(1).or_else(|| found.get(2)).unwrap();
            (matched.as_str(), start + matched.start())
        } else {
            let direct = DIRECT
                .iter()
                .find_map(|(left, right)| right.find(after).filter(|_| left.is_match(before)));
            // Two adjacent cells in a pipe table are often a header and
            // its neighbour. Require an explicit assignee for that layout.
            if direct.is_none()
                && after.trim_start().starts_with('|')
                && before
                    .rsplit(['\n', '\r'])
                    .next()
                    .is_some_and(|line| line.contains('|'))
            {
                continue;
            }
            let Some(prefix) =
                direct.or_else(|| ENTRY.find(after).filter(|_| CONTEXT.is_match(before)))
            else {
                continue;
            };
            let rest = &after[prefix.end()..];
            let value = rest[..STOP.find(rest).map_or(rest.len(), |m| m.start())].trim_end();
            (value, name.end() + prefix.end())
        };
        // Passive schedule updates and table headings are not assigned work.
        if task.len() > 256
            || !TASK.is_match(task)
            || task.starts_with("be ")
            || task
                .split_whitespace()
                .all(|s| s.starts_with(char::is_uppercase))
        {
            continue;
        }
        emit(name.start(), name.end(), "person");
        tasks(task, offset, emit);
    }
}

#[cfg(test)]
mod tests {
    use super::scan;
    #[test]
    fn named_work_has_clause_boundaries() {
        for (text, expected) in [
            (
                "Rota: Sam Cole will open the shop and Ida Kohl will sort the mail.",
                vec!["Sam Cole", "open the shop", "Ida Kohl", "sort the mail"],
            ),
            (
                "Please have Sara Bell book the room before we arrive.",
                vec!["Sara Bell", "book the room"],
            ),
            (
                "I asked Aoife Hill to print posters and mail invitations.",
                vec!["Aoife Hill", "print posters", "mail invitations"],
            ),
            (
                "Responsibility for cleaning the lab rests with Ana Silva.",
                vec!["Ana Silva", "cleaning the lab"],
            ),
            (
                "The volunteer assigned to clean the lab is Ana Silva.",
                vec!["Ana Silva", "clean the lab"],
            ),
            (
                "Assignments • Zoë Hahn: wash the mugs • Leo Kim: stack the boxes.",
                vec!["Zoë Hahn", "wash the mugs", "Leo Kim", "stack the boxes"],
            ),
        ] {
            let mut found = Vec::new();
            scan(text, &mut |a, b, _| found.push(&text[a..b]));
            assert_eq!(found, expected, "{text}");
        }
    }

    #[test]
    fn generic_work_is_public() {
        for text in [
            "Maintenance schedule for North Hall will be updated by the office.",
            "Maintenance Schedule | Network Update | Routine software maintenance |",
            "Maintenance Task List | Responsible Party | Due Date | Completion Date",
            "The new rota will be posted soon. All Staff will work shifts.",
            "Assignments | Full Name: enter your name.",
            "Public timetable. Central Station — change for airport trains.",
            "The Arts Council will fund the exhibition.",
            "The person assigned to the job is not known.",
            "The schedule for West Street is simple: check the signs.",
        ] {
            scan(text, &mut |_, _, _| panic!("masked {text}"));
        }
    }
}
