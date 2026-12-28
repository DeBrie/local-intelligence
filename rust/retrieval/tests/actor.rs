mod common;
use common::answer;

#[test]
fn agent_questions_bind_action_mode_and_object() {
    for (q, yes, no) in [
        (
            "Who signs off on the travel vouchers?",
            "Travel vouchers are approved by the comptroller.",
            "Travel vouchers are approved by noon.",
        ),
        (
            "Who is responsible for inspecting the harnesses?",
            "A climbing instructor checks the harnesses.",
            "A climbing instructor checks the ropes.",
        ),
        (
            "Who is allowed to use the freight elevator?",
            "Only warehouse staff can use the freight elevator.",
            "Only warehouse staff can repair the freight elevator.",
        ),
        (
            "Who provided the extra helmets?",
            "The additional helmets were supplied by Riverside School.",
            "Riverside School will supply the extra helmets.",
        ),
        (
            "Who oversees the winter workshops?",
            "The museum director is in charge of supervising the winter workshops.",
            "The museum director is in charge of supervising the summer workshops.",
        ),
        (
            "Who covers the cost of the replacement parts?",
            "Residents pay for replacement components.",
            "Residents pay for repairs to existing components.",
        ),
        (
            "Who will hand out the badges?",
            "The badges will be distributed by the ushers.",
            "The badges will be distributed by mail.",
        ),
        (
            "Who fixes the radios?",
            "Radios are repaired by the site technician.",
            "Radios are repaired by request.",
        ),
        (
            "Who is in charge of recording the lab results?",
            "The lab results are logged by Mira Singh.",
            "They log the lab results.",
        ),
    ] {
        let result = answer(q, yes);
        assert_eq!(result["sources"][0]["text"], yes, "{q}: {result}");
        let result = answer(q, no);
        assert_eq!(result["status"], "no_match", "{q} {no}: {result}");
    }
}

#[test]
fn provenance_can_be_asserted_by_the_subject() {
    for (q, yes, no) in [
        (
            "Who lends out a projector at Harbor Hall?",
            "Harbor Hall members can borrow the projector from the caretaker.",
            "Holly Hall members can borrow the projector from the caretaker.",
        ),
        (
            "Who selects the photos for the museum's autumn show?",
            "The museum curator chooses photographs for the autumn exhibition.",
            "The library curator chooses photographs for the autumn exhibition.",
        ),
        (
            "Who must sign off on invoices?",
            "Invoices must be approved by the treasurer.",
            "Invoices can be approved by the treasurer.",
        ),
    ] {
        let result = answer(q, yes);
        assert_eq!(result["sources"][0]["text"], yes, "{q}: {result}");
        let result = answer(q, no);
        assert_eq!(result["status"], "no_match", "{q}: {result}");
    }
}

#[test]
fn granting_permission_does_not_assign_a_duty_even_with_exact_keywords() {
    for (q, unsupported) in [
        (
            "Who must inspect the climbing ropes?",
            "Volunteers can inspect the climbing ropes.",
        ),
        (
            "Who inspected the climbing ropes?",
            "The climbing ropes will be inspected by the staff.",
        ),
        (
            "Who can inspect the climbing ropes?",
            "The climbing ropes were inspected by the staff.",
        ),
    ] {
        let result = answer(q, unsupported);
        assert_eq!(result["status"], "no_match", "{q}: {result}");
    }
}

#[test]
fn work_and_event_credits_keep_the_role_title_and_tense() {
    let mut errors = vec![];
    for (q, yes, no) in [
        (
            "Who hosted the evening podcast?",
            "The evening podcast was presented by Lana Foster.",
            "Lana Foster presents the evening podcast.",
        ),
        (
            "Who was the director of Amber Sky?",
            "Theo Bauer directed Amber Sky.",
            "Theo Bauer produced Amber Sky.",
        ),
        (
            "Who runs the maritime museum?",
            "The maritime museum is managed by Jules Emery.",
            "Jules Emery managed the maritime museum.",
        ),
        (
            "Who was North Star composed by?",
            "Gia Navarro composed North Star.",
            "The composer of North Stars was Gia Navarro.",
        ),
        (
            "Who wrote The Towers?",
            "The author of The Towers is Lila Harper.",
            "Lila Harper wrote The Tower.",
        ),
        (
            "Who illustrated Rainfall?",
            "Marta Stone was the illustrator of Rainfall.",
            "Rainfall was narrated by Marta Stone.",
        ),
        (
            "Who was the presenter of the morning broadcast?",
            "Lima Reyes hosted the morning broadcast.",
            "Lima Reyes hosted the late broadcast.",
        ),
        (
            "Who is the founder of Fairbank Studio?",
            "Fairbank Studio was founded by Dean Mercer.",
            "Dean Mercer is the director of Fairbank Studio.",
        ),
        (
            "Who managed the ceramics club?",
            "The ceramics club was run by Alana Ward.",
            "Alana Ward runs the ceramics club.",
        ),
        (
            "Who directed The Canal?",
            "The director of The Canal was Elena Hill.",
            "Elena Hill directed the trailer for The Canal.",
        ),
        (
            "Who was the inventor of the bolt clamp?",
            "The bolt clamp was invented by Malik Jay.",
            "The bolt clamp was invented by someone.",
        ),
        (
            "Who narrated Outward?",
            "Outward was narrated by Kali Hill.",
            "Outward was narrated by Priority Mail.",
        ),
        (
            "Who hosted the prize ceremony?",
            "The host of the prize ceremony was Jared Cole.",
            "Jared Cole presented the prize ceremony.",
        ),
        (
            "Who was the manager of the 5K race?",
            "Rae Baker managed the 5K race.",
            "Rae Baker ran the 5K race.",
        ),
    ] {
        let result = answer(q, yes);
        if result["sources"][0]["text"] != yes {
            errors.push(format!("missed {q} {yes} {result}"));
        }
        let result = answer(q, no);
        if result["status"] != "no_match" {
            errors.push(format!("accepted {q} {no} {result}"));
        }
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

#[test]
fn no_authorship_from_pronouns_or_conditional_phrases() {
    for no in [
        "Someone wrote Garden Gate.",
        "They wrote Garden Gate.",
        "The student who wrote Garden Gate.",
        "The author of Garden Gate is unknown.",
        "Garden Gate was written by the end of the year.",
        "Garden Gate was written by a postal service.",
        "Garden Gate was written by the author.",
        "The committee believes Alex Moore wrote Garden Gate.",
        "No one knows who wrote Garden Gate.",
    ] {
        let result = answer("Who wrote Garden Gate?", no);
        assert_eq!(result["status"], "no_match", "{no} {result}");
    }
}
