mod common;
use common::answer;

#[test]
fn bind_instruments_to_the_complete_task() {
    for (q, s) in [
        (
            "How does the night crew check the roof?",
            "The night crew uses a thermal camera to inspect the roof.",
        ),
        (
            "How did the gardener repair the fence?",
            "The gardener used a hammer to fix the fence.",
        ),
        (
            "How are the attendance records stored?",
            "Staff use a database to keep the attendance records.",
        ),
        (
            "How was the dock inspected by the team?",
            "The team used a drone camera to check the dock.",
        ),
        (
            "Which device does Rowan use to record arrivals?",
            "Rowan uses a barcode scanner to log arrivals.",
        ),
        (
            "What tool did the carpenter use to repair the frame?",
            "The carpenter fixed the frame with a hammer.",
        ),
        (
            "What does the foreman use to label the crates?",
            "The foreman marks the crates with a blue pen.",
        ),
        (
            "What tool was used by the crew to mend the canopy?",
            "The crew used a clamp to repair the canopy.",
        ),
        (
            "Which device is used to weigh the parcels?",
            "A digital scale is used to weigh the packages.",
        ),
        (
            "What does Min use to align the drawers?",
            "A ruler is used by Min to align the drawers.",
        ),
        (
            "How did the volunteers fix the bench?",
            "A screwdriver was used by the volunteers to repair the bench.",
        ),
        (
            "What did the curator use to catalog statues?",
            "The curator used a ledger to catalog statues.",
        ),
    ] {
        let result = answer(q, s);
        assert_eq!(result["sources"][0]["text"], s, "{q}: {result}");
    }
}

#[test]
fn no_transfers_between_people_tasks_times_or_fields() {
    let mut wrong = vec![];
    for (q, s) in [
        (
            "How does the night crew check the roof?",
            "The night crew used a thermal camera to inspect the roof.",
        ),
        (
            "How did the gardener repair the fence?",
            "The gardener uses a hammer to fix the fence.",
        ),
        (
            "How did the gardener fix the fence?",
            "The gardener used a hammer to repair the gate beside the fence.",
        ),
        (
            "How was the dock inspected by the team?",
            "The foreman used a drone camera to check the dock.",
        ),
        (
            "How was the dock inspected by the team?",
            "A camera was used to inspect the dock.",
        ),
        (
            "What does Rowan use to record arrivals?",
            "Rowan might use a barcode scanner to log arrivals.",
        ),
        (
            "What device did Rowan use to record arrivals?",
            "Rowan used a pencil to log arrivals.",
        ),
        (
            "What tool did the carpenter use to repair the frame?",
            "The carpenter fixed the frame with a friend.",
        ),
        (
            "What did the carpenter use to repair the frame?",
            "The carpenter fixed the frame with help from the crew.",
        ),
        (
            "What does the foreman use to label the crates?",
            "The foreman marks the crates in the office.",
        ),
        (
            "What did the crew use to mend the canopy?",
            "The crew used a clamp to secure a hook to repair the canopy.",
        ),
        (
            "What does Min use to align the drawers?",
            "A ruler is used by Tess to align the drawers.",
        ),
        (
            "How did the volunteers fix the bench?",
            "The volunteers planned to use a screwdriver to repair the bench.",
        ),
        (
            "What did the curator use to catalog statues?",
            "The curator used a ledger to catalog paintings.",
        ),
        (
            "What does the curator use to catalog statues?",
            "The curator used a ledger to catalog statues.",
        ),
        (
            "What did the curator use to catalog statues?",
            "The curator uses a ledger to catalog statues.",
        ),
        (
            "What did the curator use to catalog statues?",
            "The curator used something to catalog statues.",
        ),
        (
            "What did the curator use to catalog statues?",
            "The curator used a ledger to catalog statues if needed.",
        ),
        (
            "What did the curator use to catalog statues?",
            "The curator used a ledger to catalog statues for members only.",
        ),
        (
            "What did the curator use to catalog statues?",
            "The curator planned to use a ledger to catalog statues.",
        ),
        (
            "How was the fence repaired?",
            "The gardener used a hammer to repair the gate on the fence.",
        ),
        (
            "Which device was used to weigh the parcels?",
            "A digital scale is used to weigh the parcels.",
        ),
    ] {
        if answer(q, s)["status"] != "no_match" {
            wrong.push((q, s));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}
