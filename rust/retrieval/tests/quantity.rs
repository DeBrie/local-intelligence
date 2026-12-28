mod common;
use common::answer;

#[test]
fn count_binds_item_participants_and_limits() {
    for (q, source, distractor) in [
        (
            "How many sketchbooks can a student have on loan at once?",
            "Students may borrow four sketchbooks at a time.",
            "Students may borrow four sketchbooks per term.",
        ),
        (
            "How many rooms does the castle tour visit in the annex?",
            "The castle tour covers seven rooms in the annex.",
            "The castle tour covers seven rooms near the annex.",
        ),
        (
            "How many headsets come with a practice session at North Tower?",
            "North Tower includes three headsets in each rehearsal booking.",
            "North Tower includes three headsets in each recording booking.",
        ),
        (
            "How many spare tubes come with a new bike?",
            "The shop includes two spare tubes with every new bicycle.",
            "The shop includes two spare tubes with every used bicycle.",
        ),
        (
            "How many bus tickets does each trainee get from the academy?",
            "The academy gives each trainee six bus tickets.",
            "The academy gives each instructor six bus tickets.",
        ),
        (
            "How many seats are set aside for guests of the orchestra?",
            "The hall reserves twelve seats for the orchestra's guests.",
            "The hall reserves twelve seats for the orchestra's staff.",
        ),
        (
            "How many chairs in the first row does the playhouse hold for afternoon performances?",
            "The playhouse sets aside eight front-row chairs for each matinee.",
            "The playhouse sets aside eight front-row chairs for each evening performance.",
        ),
        (
            "How many access cards does the landlord provide for each flat?",
            "The landlord issues three access cards per apartment.",
            "The landlord issues three access cards per tenant.",
        ),
        (
            "How many jackets does the school provide per pupil?",
            "The school supplies two jackets to each student.",
            "The school supplies two jackets to each teacher.",
        ),
        (
            "How many tea packets does the cafe reserve for telephone orders?",
            "The cafe sets aside five packets of tea for phone orders.",
            "The cafe sets aside five boxes of tea for phone orders.",
        ),
        (
            "How many folding bikes can each person take on a Seabird ferry?",
            "Seabird ferry allows two folding bicycles per passenger.",
            "Seabird ferry allows two folding bicycles per reservation.",
        ),
    ] {
        let found = answer(q, source);
        assert_eq!(found["sources"][0]["text"], source, "{q} {found}");
        let rejected = answer(q, distractor);
        assert_eq!(rejected["status"], "no_match", "{q} {rejected}");
    }
}

#[test]
fn changing_the_quantity_owner_or_condition_requires_abstention() {
    let q = "How many seats are set aside for guests of the conductor?";
    for unsupported in [
        "The venue no longer reserves six seats for the conductor's guests.",
        "The venue might reserve six seats for the conductor's guests.",
        "The venue reserves six seats for the conductor's guests during summer.",
        "The venue reserves six seats per family for the conductor's guests.",
        "The venue reserves six tables of seats for the conductor's guests.",
        "The venue reserves six seats for the guests' conductor.",
        "The venue reserves six seats for the conductor's guests. The venue reserves nine seats for the conductor's guests.",
    ] {
        let result = answer(q, unsupported);
        assert_eq!(result["status"], "no_match", "{unsupported}: {result}");
    }
}

#[test]
fn count_does_not_transfer_across_reversed_roles() {
    let q = "How many fuel vouchers does the depot receive from the division?";
    let valid = "The division gives the depot five fuel vouchers.";
    assert_eq!(answer(q, valid)["sources"][0]["text"], valid);
    for unsupported in [
        "The depot gives the division five fuel vouchers.",
        "The division gives the depot five boxes of fuel vouchers.",
        "The division gives the depot five fuel vouchers per vehicle.",
        "The division owes the depot five fuel vouchers.",
    ] {
        let result = answer(q, unsupported);
        assert_eq!(result["status"], "no_match", "{unsupported}: {result}");
    }
}

#[test]
fn bundled_counts_require_matching_resources_and_qualifiers() {
    let q = "How many projectors are included in a training session at Studio A?";
    let valid = "Studio A includes two projectors in each training booking.";
    assert_eq!(answer(q, valid)["sources"][0]["text"], valid);
    for unsupported in [
        "Studio B includes two projectors in each training booking.",
        "Studio A includes two projectors in each training booking for members.",
        "Studio A includes two projector screens in each training booking.",
        "Studio A includes two projectors in each practice booking.",
    ] {
        let result = answer(q, unsupported);
        assert_eq!(result["status"], "no_match", "{unsupported}: {result}");
    }
}

#[test]
fn completed_actions_bind_agent_item_and_destination() {
    for (q, fact, unsupported) in [
        (
            "How many repair kits did the marina buy in April?",
            "The marina purchased eight repair kits in April.",
            "The marina purchased eight repair kits in March.",
        ),
        (
            "How many boxes of gloves did the lab order from West Goods?",
            "The lab ordered six glove boxes from West Goods.",
            "West Goods ordered six glove boxes from the lab.",
        ),
        (
            "How many maps did the guides hand out on Friday?",
            "The guides distributed nineteen maps on Friday.",
            "The guides will distribute nineteen maps on Friday.",
        ),
        (
            "How many receipts did the shop send to the auditors?",
            "The shop sent the auditors twelve receipts.",
            "The auditors sent the shop twelve receipts.",
        ),
        (
            "How many dictionaries did the college give the school?",
            "The college gave nine dictionaries to the school.",
            "The school gave nine dictionaries to the college.",
        ),
        (
            "How many songs did the choir perform at the opening?",
            "The choir performed eight songs at the opening.",
            "The choir performed eight songs at the closing.",
        ),
    ] {
        let found = answer(q, fact);
        assert_eq!(found["sources"][0]["text"], fact, "{q} {found}");
        let rejected = answer(q, unsupported);
        assert_eq!(rejected["status"], "no_match", "{q} {rejected}");
    }
}

#[test]
fn count_of_completed_actions_excludes_non_events() {
    let q = "How many sensors did the plant order?";
    for unsupported in [
        "The plant orders four sensors.",
        "The plant will order four sensors.",
        "The plant planned to order four sensors.",
        "The plant ordered four sensors for each workshop.",
        "The plant ordered four boxes of sensors.",
        "The plant ordered four replacement sensors.",
        "The plant ordered four sensors if the trial succeeded.",
    ] {
        let rejected = answer(q, unsupported);
        assert_eq!(rejected["status"], "no_match", "{unsupported} {rejected}");
    }
}

#[test]
fn lending_limits_require_both_parties_and_the_same_period() {
    let q = "How many costumes can a performer borrow from the wardrobe each term?";
    for fact in [
        "The wardrobe lends each performer five costumes per term.",
        "The wardrobe lends five costumes to each performer every term.",
        "The wardrobe loans five costumes per performer per term.",
    ] {
        let found = answer(q, fact);
        assert_eq!(found["sources"][0]["text"], fact, "{q} {found}");
    }
    for unsupported in [
        "The wardrobe lends each performer five costumes per year.",
        "The wardrobe lends each performer five costumes.",
        "The wardrobe lends each director five costumes per term.",
        "The wardrobe lends performers five costumes per term.",
        "The wardrobe lent each performer five costumes last term.",
        "Each performer lends the wardrobe five costumes per term.",
        "The wardrobe sells each performer five costumes per term.",
        "The wardrobe lends each performer five hats per term.",
        "The wardrobe lends each performer five costumes per term during festivals.",
    ] {
        let rejected = answer(q, unsupported);
        assert_eq!(rejected["status"], "no_match", "{unsupported} {rejected}");
    }
}

#[test]
fn borrowing_preserves_individual_scope() {
    let q = "How many scores may one singer borrow from the choir at once?";
    for fact in [
        "The choir lends three scores per singer at a time.",
        "The choir loans each singer three scores at once.",
    ] {
        let found = answer(q, fact);
        assert_eq!(found["sources"][0]["text"], fact, "{q} {found}");
    }
    for unsupported in [
        "The choir lends three scores per singer each week.",
        "The choir lends three scores per singer at a time for rehearsals.",
        "The choir used to lend three scores per singer at a time.",
        "The choir lends a singer three scores at a time for each performance.",
        "The choir lends three copies of a score per singer at a time.",
        "The choir lends three scores to the singers at a time.",
    ] {
        let rejected = answer(q, unsupported);
        assert_eq!(rejected["status"], "no_match", "{unsupported} {rejected}");
    }
}

#[test]
fn completed_transfer_requires_delivery_not_just_dispatch() {
    let q = "How many books did the archive get from the publisher?";
    for fact in [
        "The archive received sixty books from the publisher.",
        "The publisher gave the archive sixty books.",
        "The publisher gave sixty books to the archive.",
    ] {
        let found = answer(q, fact);
        assert_eq!(found["sources"][0]["text"], fact, "{q} {found}");
    }
    for unsupported in [
        "The publisher sent sixty books to the archive.",
        "The archive gave sixty books to the publisher.",
        "The publisher gave sixty books to the archive last week and ten today.",
        "The publisher planned to give sixty books to the archive.",
    ] {
        let rejected = answer(q, unsupported);
        assert_eq!(rejected["status"], "no_match", "{unsupported} {rejected}");
    }
}

#[test]
fn rate_and_loan_duration_are_distinct() {
    let q = "How many recordings can a subscriber borrow from the collection each year?";
    for fact in [
        "The collection lends each subscriber twelve recordings annually.",
        "The collection loans twelve recordings per subscriber a year.",
    ] {
        let found = answer(q, fact);
        assert_eq!(found["sources"][0]["text"], fact, "{q} {found}");
    }
    for unsupported in [
        "The collection lends each subscriber twelve recordings monthly.",
        "The collection lends each subscriber twelve recordings for a year.",
        "The collection lends each subscriber twelve recordings in the first year.",
        "The collection lends each subscriber twelve recordings at a time.",
    ] {
        let rejected = answer(q, unsupported);
        assert_eq!(rejected["status"], "no_match", "{unsupported} {rejected}");
    }
}

#[test]
fn stated_loan_limit_and_named_print_runs_bind_to_their_units() {
    for (q, fact, unsupported) in [
        (
            "How many puzzles can one family borrow from the river branch?",
            "The river branch lends up to four puzzles per family.",
            "The river branch lends up to four puzzles per visitor.",
        ),
        (
            "How many paperbacks did Lark House print of The Last Tram?",
            "Lark House printed 600 paperback copies of The Last Tram.",
            "Lark House printed 600 hardcover copies of The Last Tram.",
        ),
        (
            "How many hardbacks did Indigo Books print of Night Flight?",
            "Indigo Books printed 700 hardback copies of Night Flight.",
            "Indigo Books printed up to 700 hardback copies of Night Flight.",
        ),
    ] {
        let found = answer(q, fact);
        assert_eq!(found["sources"][0]["text"], fact, "{q} {found}");
        let rejected = answer(q, unsupported);
        assert_eq!(rejected["status"], "no_match", "{q} {rejected}");
    }
}

#[test]
fn receipt_and_issue_keep_sender_receiver_and_scope() {
    for q in [
        "How many meal tokens does each steward receive from the club per shift?",
        "How many meal tokens is each steward issued by the club per shift?",
    ] {
        for fact in [
            "Each steward gets four meal tokens from the club per shift.",
            "Each steward is given four meal tokens by the club per shift.",
            "The club issues each steward four meal tokens per shift.",
            "The club gives four meal tokens to each steward per shift.",
            "The club supplies each steward with four meal tokens per shift.",
        ] {
            let found = answer(q, fact);
            assert_eq!(found["sources"][0]["text"], fact, "{q} {fact} {found}");
        }
        for fact in [
            "The club receives four meal tokens from each steward per shift.",
            "The club is issued four meal tokens by each steward per shift.",
            "Each steward receives four meal tokens at the club per shift.",
            "Each steward is issued four meal tokens by the club per week.",
            "Each steward was issued four meal tokens by the club per shift.",
            "Each steward receives four packs of meal tokens from the club per shift.",
            "Each steward may receive four meal tokens from the club per shift.",
            "The club gives four meal tokens to stewards per shift.",
            "The club gives each steward four meal tokens per shift for volunteers.",
        ] {
            let found = answer(q, fact);
            assert_eq!(found["status"], "no_match", "{q} {fact} {found}");
        }
    }
}

#[test]
fn completed_receipts_and_present_allocations_are_distinct() {
    for (q, fact, other) in [
        (
            "How many maps was the guide given at Pine Lodge?",
            "The guide received two maps at Pine Lodge.",
            "The guide is given two maps at Pine Lodge.",
        ),
        (
            "How many helmets did the crew receive from the port?",
            "The crew was supplied with six helmets by the port.",
            "The port was supplied with six helmets by the crew.",
        ),
        (
            "How many radio batteries does each captain get for the crossing?",
            "Every captain is issued four radio batteries for the crossing.",
            "Every captain is issued four radio batteries before the crossing.",
        ),
        (
            "How many clamps are included in a starter kit?",
            "Each starter kit is supplied with three clamps.",
            "Each starter kit is supplied with three replacement clamps.",
        ),
        (
            "How many pads does each repair kit contain?",
            "Every repair kit comes with eight pads.",
            "Every repair kit comes with eight pads for outdoor use.",
        ),
        (
            "How many spools are supplied with a loom?",
            "A loom includes two spools.",
            "A loom can include two spools.",
        ),
    ] {
        let found = answer(q, fact);
        assert_eq!(found["sources"][0]["text"], fact, "{q} {fact} {found}");
        let rejected = answer(q, other);
        assert_eq!(rejected["status"], "no_match", "{q} {other} {rejected}");
    }
}
