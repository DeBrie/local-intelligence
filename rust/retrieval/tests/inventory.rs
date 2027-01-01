mod common;
use common::answer;

#[test]
fn inventory_requires_the_same_holder_item_and_scope() {
    for (q, fact, wrong) in [
        (
            "How many technicians work for Rose Theatre?",
            "Rose Theatre employs three technicians.",
            "Rose Theatre employs three technicians per show.",
        ),
        (
            "How many technicians does Rose Theatre have on staff?",
            "Rose Theatre employs three technicians.",
            "Rose Theatre hires three technicians for April.",
        ),
        (
            "How many loading bays are there at East Warehouse?",
            "East Warehouse has three loading bays.",
            "East Warehouse has three loading bays in the proposal.",
        ),
        (
            "How many staff entrances are there at Walker Hall?",
            "Walker Hall has two entrances for staff.",
            "Walker Hall has two entrances for customers.",
        ),
        (
            "How many boat berths does Lake Marina have?",
            "Lake Marina has five berths for boats.",
            "Lake Marina has five boats for staff.",
        ),
    ] {
        let found = answer(q, fact);
        assert_eq!(found["sources"][0]["text"], fact, "{q} {found}");
        for other in [
            wrong.to_owned(),
            fact.replace(" has ", " had ")
                .replace(" employs ", " employed "),
            fact.replace(" has ", " may have ")
                .replace(" employs ", " may employ "),
            fact.replace(" has ", " no longer has ")
                .replace(" employs ", " no longer employs "),
        ] {
            let rejected = answer(q, &other);
            assert_eq!(rejected["status"], "no_match", "{q} {other} {rejected}");
        }
    }
}
