mod common;
use common::answer;

#[test]
fn compare_rates_and_the_party_receiving_or_paying() {
    for (question, claim) in [
        (
            "What is the hourly fee for a kayak at the marina?",
            "The marina charges $9 an hour for a kayak.",
        ),
        (
            "What is the monthly fee for storing a bicycle at the depot?",
            "The depot charges £5 per month to store a bicycle.",
        ),
        (
            "What is the daily price of a family pass at the reserve?",
            "The reserve charges ten dollars per day for a family pass.",
        ),
        (
            "How much do dental assistants earn from the clinic per week?",
            "The clinic pays dental assistants $620 each week.",
        ),
        (
            "How much do interns earn from the college per month?",
            "The college pays interns $700 a month.",
        ),
        (
            "How much do residents get back from the council for a returned bin?",
            "The council refunds residents £15 for a returned bin.",
        ),
        (
            "What fee do students pay for each session at the studio?",
            "The studio charges students six dollars per session.",
        ),
        (
            "What does it cost to have a suit cleaned at the hotel?",
            "The hotel charges a fixed fee of 15 euros to clean a suit.",
        ),
        (
            "How much does it cost to have a label printed at the workshop?",
            "The workshop charges £3 to print a label.",
        ),
        (
            "What deposit do I need for a sound system?",
            "A sound system requires a refundable deposit of $50.",
        ),
        (
            "How much do I have to put down to reserve the chapel?",
            "A chapel booking requires a deposit of £80.",
        ),
        (
            "What deposit do I need to book a cabin?",
            "A booking deposit of £15 secures a cabin.",
        ),
    ] {
        let result = answer(question, claim);
        assert_eq!(result["sources"][0]["text"], claim, "{question}: {result}");
    }
}

#[test]
fn conflicting_amounts_or_changed_beneficiaries_do_not_establish_price() {
    for (q, claim) in [
        (
            "What deposit do I need for a tent?",
            "A tent requires a deposit of £9 for students.",
        ),
        (
            "What deposit do I need for a tent?",
            "A tent requires a deposit of 9 dollars plus tax.",
        ),
        (
            "What deposit do I need for a tent?",
            "A tent requires a refundable deposit of £9 in summer.",
        ),
        (
            "What is the nightly fee for a tent at the lake?",
            "The lake charges €8 per week for a tent.",
        ),
        (
            "What is the nightly fee for a tent at the lake?",
            "The lake charges €8 per night for a tent in August.",
        ),
        (
            "What is the nightly fee for a tent at the lake?",
            "The lake charges €8 per night for a tent. The lake charges €6 per night for a tent.",
        ),
        (
            "What is the nightly fee for a tent at the lake?",
            "The lake charges a deposit of €8 per night for a tent.",
        ),
        (
            "What is the monthly fee for storing a bike at the depot?",
            "The depot charges £5 per month to rent a bike.",
        ),
        (
            "What is the monthly fee for storing a bike at the depot?",
            "The station charges £5 per month to store a bike.",
        ),
        (
            "What is the weekly price of a tent at the park?",
            "The park charges a flat fee of €4 per child per week for a tent.",
        ),
        (
            "How much do nurses earn from the clinic per week?",
            "The clinic pays nurses $4 per hour.",
        ),
        (
            "How much do nurses earn from the clinic per week?",
            "Nurses pay the clinic $40 per week.",
        ),
        (
            "How much do nurses earn from the clinic per week?",
            "The clinic pays nurses a bonus of $90 per week.",
        ),
        (
            "How much do nurses earn from the clinic per week?",
            "The clinic pays nurses $90 per week if they work weekends.",
        ),
        (
            "How much do nurses earn from the clinic per week?",
            "The clinic pays doctors $90 per week.",
        ),
        (
            "How much do residents get back from the council for a returned bin?",
            "The council charges residents £15 for a returned bin.",
        ),
        (
            "How much do residents get back from the council for a returned bin?",
            "Residents refund the council £15 for a returned bin.",
        ),
        (
            "How much do residents get back from the council for a returned bin?",
            "The council refunds residents a £15 voucher for a returned bin.",
        ),
        (
            "What does it cost to have a suit cleaned at the hotel?",
            "The hotel charges £5 to clean a coat.",
        ),
        (
            "What does it cost to have a suit cleaned at the hotel?",
            "The hotel charges £5 to repair a suit.",
        ),
        (
            "What deposit do I need to book a cabin?",
            "A booking deposit of £15 secures a boat.",
        ),
        (
            "What deposit do I need to book a cabin?",
            "A booking fee of £15 secures a cabin.",
        ),
        (
            "What deposit do I need to book a cabin?",
            "A booking deposit of £15 secures a cabin for employees.",
        ),
        (
            "How much does the team pay its drivers per hour?",
            "The team pays its drivers a bonus of £6 per hour.",
        ),
        (
            "How much does the museum charge adults for admission?",
            "The museum charges adults a deposit of £6 for admission.",
        ),
        (
            "What is the hiring deposit for a van?",
            "The hiring deposit for a van includes a £10 fee.",
        ),
    ] {
        let result = answer(q, claim);
        assert_eq!(result["status"], "no_match", "{q}: {claim} {result}");
    }
}
