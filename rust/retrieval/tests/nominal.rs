mod common;
use common::answer;

#[test]
fn past_nominal_events_bind_people_tasks_and_values() {
    let mut errors = Vec::new();
    for (text, yes, no) in [
        (
            "The council's approval of the ferry route triggered a celebration.",
            "Who approved the ferry route?",
            "Who rejected the ferry route?",
        ),
        (
            "The examination of the mural by an art curator took two hours.",
            "How long did the art curator take to examine the mural?",
            "How long did the artist take to examine the mural?",
        ),
        (
            "The museum’s purchase of a portrait took place on Sunday.",
            "When did the museum buy the portrait?",
            "Where did the museum buy the portrait?",
        ),
        (
            "The inspection of the pressure valves by the mechanic occurred in the garage.",
            "Where did the mechanic inspect the pressure valves?",
            "Where did the mechanic inspect the relief valves?",
        ),
        (
            "The selection of a new manager by the board prompted an inquiry.",
            "Who chose the new manager?",
            "Who chose the board?",
        ),
        (
            "The engineer's installation of the radio took three days.",
            "How long did the engineer take to install the radio?",
            "How long did the engineer take to replace the radio?",
        ),
        (
            "Nina Reed's translation of the diary took place in the library.",
            "Where did Nina Reed translate the diary?",
            "Where did Nina Reed translate the memoir?",
        ),
        (
            "The rejection of the appeal by a judge surprised the claimant.",
            "Who rejected the appeal?",
            "Who rejected the claimant?",
        ),
        (
            "The builders' construction of the jetty took place in 2016.",
            "When did the builders build the jetty?",
            "When did the builders remove the jetty?",
        ),
    ] {
        let result = answer(yes, text);
        if result["sources"][0]["text"] != text {
            errors.push(format!("missed {yes}: {text}"));
        }
        if answer(no, text)["status"] != "no_match" {
            errors.push(format!("accepted {no}: {text}"));
        }
    }
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn a_mention_or_a_different_event_is_insufficient() {
    let mut errors = Vec::new();
    for (q, text) in [
        (
            "Who approved the crossing?",
            "The council's approval of the crossing was expected on Friday.",
        ),
        (
            "Who approved the crossing?",
            "The council's approval of the crossing might have triggered a dispute.",
        ),
        (
            "Who approved the crossing?",
            "The proposed approval of the crossing by a council prompted a dispute.",
        ),
        (
            "Who approved the crossing?",
            "Reports of the committee's approval of the crossing triggered a dispute.",
        ),
        (
            "Who approved the crossing?",
            "The approval of the crossing by Friday triggered a dispute.",
        ),
        (
            "When did the engineer inspect the roof?",
            "The engineer's inspection of the roof was planned for Monday.",
        ),
        (
            "When did the engineer inspect the roof?",
            "The engineer's inspection of the roof prompted a complaint on Monday.",
        ),
        (
            "How long did the driver take to deliver the crates?",
            "The driver's delivery of the crates took two hours to arrange.",
        ),
        (
            "Who inspected the roof?",
            "The inspector's rejection of the roof prompted a complaint.",
        ),
        (
            "Who reviews the agenda?",
            "The manager's review of the agenda occurred in the hall.",
        ),
        (
            "Who repaired the scooter?",
            "The repair of the scooter by the mechanic will take two hours.",
        ),
        (
            "Who repaired the scooter?",
            "The repair of the scooter by the mechanic took two hours to schedule.",
        ),
        (
            "Who examined the auditor?",
            "The auditor's examination of the artist took two hours.",
        ),
        (
            "Who installed the antenna?",
            "The technician's installation of the antenna was only a suggestion.",
        ),
        (
            "Where did the planner review the budget?",
            "The review of the planner by the budget committee occurred in the office.",
        ),
        (
            "Who purchased the machine?",
            "The purchase of the machine by [REDACTED] took three weeks.",
        ),
        ("Who rejected the loan?", "A rumor about the committee's rejection of the loan caused a panic."),
        ("Who examined the building?", "A report about the engineer’s examination of the building surprised the owner."),
        ("When did the council review the rules?", "News of the council's review of the rules reached residents on Tuesday."),
        ("Who repaired the kiln?", "The repair of the kiln by the mechanic was canceled before the vote took place on Saturday."),
        ("Who repaired the radios?", "The repair of the radios by a mechanic was postponed until July."),
        ("Who approved the port?", "A plan for the director's approval of the port caused an uproar."),
        ("Who examined the model?", "The examination of the model by a team was rescheduled and the vote took place in July."),
        ("When did the caretaker review the drawings?", "The caretaker’s review of the drawings was held back until Friday."),
    ] {
        if answer(q, text)["status"] != "no_match" {
            errors.push(format!("accepted {q}: {text}"));
        }
    }
    assert!(errors.is_empty(), "{errors:#?}");
}
