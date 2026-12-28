mod common;
use common::answer;

#[test]
fn durations_bind_to_the_action_and_its_participants() {
    for (question, evidence, distractor) in [
        (
            "How long does the bakery take to package cakes?",
            "The bakery requires two days to package cakes.",
            "The bakery requires two days to package iced cakes.",
        ),
        (
            "How many weeks can I keep a camera from Greystone Library?",
            "Greystone Library loans cameras for a fortnight.",
            "Greystone Library loans cameras to local clubs for a fortnight.",
        ),
        (
            "How long can staff borrow a company van?",
            "Staff may check out company vans for up to three days.",
            "Visitors may check out company vans for staff for up to three days.",
        ),
        (
            "How long does a standard repair take?",
            "Standard repairs require six days.",
            "Standard repairs require six days of advance notice.",
        ),
        (
            "How long are security recordings kept?",
            "Security recordings are deleted after 90 days.",
            "Security recordings are deleted after 90 days if the supervisor agrees.",
        ),
        (
            "How long can a visitor pass be used?",
            "Visitor passes are valid for 90 days.",
            "Visitor passes are valid for 90 days after a paid extension.",
        ),
        (
            "How long does the depot store invoices?",
            "The depot retains invoices for five years.",
            "The depot retains damaged invoices for five years.",
        ),
    ] {
        let response = answer(question, evidence);
        assert_eq!(
            response["sources"][0]["text"], evidence,
            "{question}: {response}"
        );
        let rejected = answer(question, distractor);
        assert_eq!(rejected["status"], "no_match", "{question}: {rejected}");
    }
}

#[test]
fn conflicting_periods_and_changed_roles_cannot_establish_duration() {
    let cases = [
        ("How long are security recordings kept?", "Security recordings are deleted after 90 days. Security recordings are deleted after 30 days."),
        ("How long are security recordings kept?", "Security recordings are never deleted after 90 days."),
        ("How long are security recordings kept?", "The security recordings are reviewed after 90 days."),
        ("How long does the depot retain film?", "The depot stores expired film for five years."),
        ("How long does the depot retain film?", "The depot could retain film for five years."),
        ("How long can staff borrow a van?", "Staff may check out a van for three days at most if needed."),
        ("How long can staff borrow a van?", "Staff may check out a van for three days of training."),
        ("How long can staff borrow a van?", "Staff may check out van keys for three days."),
        ("How long can staff borrow a van?", "Staff may check out a van for three days every month."),
        ("How many days can staff borrow a van?", "Staff may check out a van for three hours."),
        ("How many hours does a standard repair take?", "Standard repairs require six days."),
        ("How long does a visitor pass remain valid?", "Visitor passes are valid for three days of training."),
        ("How long does a visitor pass remain valid?", "A weekend visitor pass is valid for three days."),
        ("How long can I borrow a trailer from the depot?", "The depot loans trailers to staff for five days."),
        ("How long can I borrow a trailer from the depot?", "Staff loan trailers to the depot for five days."),
        ("How long can I borrow a trailer from the depot?", "The depot loans out trailers for [REDACTED] days."),
        ("How long does the bakery take to package cakes?", "The bakery requires two days to package wedding cakes."),
        ("How long does the bakery take to package cakes?", "The bakery requires two days to deliver cakes."),
    ];
    let mut wrong = vec![];
    for (question, text) in cases {
        let response = answer(question, text);
        if response["status"] != "no_match" {
            wrong.push((question, text))
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}
