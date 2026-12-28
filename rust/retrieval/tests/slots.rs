mod common;
use common::answer;
use serde_json::json;

#[test]
fn one_detail_can_change_position_without_changing_its_role() {
    for (question, source, other) in [
        (
            "Where does the choir practice on Mondays?",
            "The choir rehearses in the hall on Mondays.",
            "The choir rehearses in the hall on Fridays.",
        ),
        (
            "When does the school begin rehearsals?",
            "The school starts rehearsals on Tuesday.",
            "The school starts rehearsals at two different venues.",
        ),
        (
            "What time does the boat leave?",
            "The boat departs at 16:05.",
            "The boat departs on Saturdays.",
        ),
        (
            "Where is the backup radio kept at the station?",
            "The station stores a spare radio in the top drawer.",
            "The station repairs a spare radio in the top drawer.",
        ),
        (
            "Where should volunteers drop off parcels?",
            "Volunteers leave packages at reception.",
            "Staff leave packages at reception.",
        ),
        (
            "How often are the filters inspected at the pool?",
            "The pool checks the filters every other week.",
            "The pool checks the filters in two weeks.",
        ),
        (
            "Which court is reserved for visitors?",
            "The club sets aside court five for visitors.",
            "The club sets aside court five for members.",
        ),
        (
            "What color crate does the farm use to pack oranges?",
            "The farm packs oranges in a red crate.",
            "The farm packs red oranges in a crate.",
        ),
        (
            "What does the office use to hold receipts?",
            "The office keeps receipts in a tin.",
            "The office keeps receipts in a room without a tin.",
        ),
        (
            "Where can I purchase stamps at the museum?",
            "The museum sells stamps at the front desk.",
            "The museum sells stamps to the front desk.",
        ),
        (
            "Why does the caretaker shut the gate?",
            "The caretaker closes the gate because deer eat the roses.",
            "The caretaker closes the gate so late that the alarm sounds.",
        ),
    ] {
        let result = answer(question, source);
        assert_eq!(result["sources"][0]["text"], source, "{question}: {result}");
        let result = answer(question, other);
        assert_eq!(result["status"], "no_match", "{question}: {result}");
    }
}

#[test]
fn abstain_on_conflicting_details_even_below_limit() {
    for (question, source) in [
        ("Where is the backup radio kept at the station?", "The station stores a spare radio in the cabinet. The station keeps a backup radio in the drawer."),
        ("When does the school start rehearsals?", "The school begins rehearsals on Friday. The school starts rehearsals on Monday."),
        ("How often are the filters inspected at the pool?", "The pool checks the filters every week. The pool inspects the filters every month."),
    ]{
        let result=answer(question,source);
        assert_eq!(result["status"],"no_match","{question}: {result}");
    }
}

#[test]
fn unsupported_variants_decline_even_in_isolation() {
    for (source, question) in [
        (
            "Suppose the director authorizes the loan.",
            "Who approves the loan?",
        ),
        (
            "Imagine the clerk signs off on the permit.",
            "Who approves the permit?",
        ),
        (
            "Few believe the agency supplies the masks.",
            "Who provides the masks?",
        ),
        (
            "Researchers doubt the council organizes the fair.",
            "Who arranges the fair?",
        ),
        (
            "The report must be signed by New Year's Eve.",
            "Who must sign the report?",
        ),
        (
            "The badges are handed out by Christmas Day.",
            "Who distributes the badges?",
        ),
        (
            "The parcels are sent by Express Mail.",
            "Who sends the parcels?",
        ),
        (
            "The applications are approved by default.",
            "Who signs off on the applications?",
        ),
        (
            "The producer organized the fashion show.",
            "Who arranged the fashion exhibition?",
        ),
        (
            "The committee is allowed to select the applicants.",
            "Who must choose the applicants?",
        ),
        (
            "The volunteers must collect the tickets.",
            "Who collected the tickets?",
        ),
        (
            "The curator will inspect the paintings.",
            "Who checked the paintings?",
        ),
        (
            "The club members can borrow radios from the instructor.",
            "Who lends radios at the library?",
        ),
        (
            "The technician repairs the museum's cameras.",
            "Who repairs the museum's printers?",
        ),
        (
            "The staff teach the history of the theatre.",
            "Who teaches the history of theatre management?",
        ),
        (
            "The school arranges tours of the library.",
            "Who organizes tours of the school?",
        ),
        (
            "Suppose the theatre sets aside six seats for guests.",
            "How many seats are reserved for guests?",
        ),
        (
            "Few believe the hotel includes two meals with each booking.",
            "How many meals come with a booking?",
        ),
        (
            "Rumours suggest the club reserves four tables for sponsors.",
            "How many tables are reserved for sponsors?",
        ),
        (
            "Perhaps the travel agent includes three vouchers with each ticket.",
            "How many vouchers come with a ticket?",
        ),
        (
            "The college issues three permits per student.",
            "How many permits does the college provide for the students in total?",
        ),
        (
            "The venue sets aside five seats for each guest.",
            "How many seats are reserved for all guests combined?",
        ),
        (
            "The tour covers six countries.",
            "How many countries does tour A visit?",
        ),
        (
            "The carton contains ten eggs.",
            "How many grade A eggs does the carton contain?",
        ),
        (
            "The club supplies three vitamin tablets per runner.",
            "How many vitamin A tablets does the club provide per runner?",
        ),
        (
            "The airport allows two bags per passenger.",
            "How many bags may a passenger take on the train?",
        ),
        (
            "The airline allows two bags per booking.",
            "How many bags can a passenger bring on the airline?",
        ),
        (
            "The volunteer issues three boxes of matches.",
            "How many matches does the volunteer provide?",
        ),
        (
            "The bank gives visitors four credit cards.",
            "How many credit cards do visitors give the bank?",
        ),
        (
            "The theatre sets aside eight front row seats for matinees.",
            "How many front row seats are reserved for evening performances?",
        ),
        (
            "Members may borrow four books each month.",
            "How many books can a member borrow at once?",
        ),
        (
            "The cabin package includes two beds for children.",
            "How many beds for adults come with the cabin package?",
        ),
        (
            "The board gathers in three days.",
            "How often does the board meet?",
        ),
        (
            "The choir rehearses after two days.",
            "How often does the choir practice?",
        ),
        (
            "The post office closes in ten minutes.",
            "What time does the post office shut?",
        ),
        (
            "The choir meets on the first Monday of June.",
            "How often does the choir meet?",
        ),
        (
            "The group meets at two different venues.",
            "What time does the group meet?",
        ),
        (
            "The tickets are issued by a national agency.",
            "Where are the tickets issued?",
        ),
        (
            "The forms are checked by a fully remote regional office.",
            "Where are the forms inspected?",
        ),
        (
            "The cards are distributed by the local charity.",
            "Where are the cards handed out?",
        ),
        (
            "The club meets so rarely that members forget each other's names.",
            "Why does the club meet?",
        ),
        (
            "The curator checks the cases so carefully that nothing escapes her notice.",
            "Why does the curator inspect the cases?",
        ),
        (
            "The hall closes so late that the cleaners miss their bus.",
            "Why does the hall shut?",
        ),
        (
            "The gallery stores the photos in a folder on the desk.",
            "Where are the photographs stored at the museum?",
        ),
        (
            "The telephone is on the wall beside the door.",
            "Where can I find the extra phone?",
        ),
        (
            "The nurse stores the pills in a ward lacking a cabinet.",
            "What does the nurse use to hold the pills?",
        ),
        (
            "The library keeps the maps in a room without a cupboard.",
            "What does the library use to store the maps?",
        ),
        (
            "The spare keys are on the table in the lobby.",
            "Where are the master keys?",
        ),
        (
            "The project requires six months of funding.",
            "How long does the project take?",
        ),
        (
            "The workshop runs for three weeks in spring.",
            "How long does the workshop last in autumn?",
        ),
        (
            "The council stores the public records for three years.",
            "How long does the council hold confidential records?",
        ),
        (
            "The council stores the public records for three years.",
            "How long does the bank hold the public records?",
        ),
        (
            "The receipt is deleted after thirty days.",
            "How long is the invoice retained?",
        ),
        (
            "The museum pass is valid for six months.",
            "How long can the season pass be used?",
        ),
        (
            "Members can borrow cameras for three weeks.",
            "How long can visitors keep borrowed cameras?",
        ),
        (
            "The club lends kayaks to instructors for a fortnight.",
            "How many weeks can students borrow kayaks from the club?",
        ),
        (
            "The studio lends out microphones for a week.",
            "How long can I borrow microphones from the theatre?",
        ),
        (
            "The bank takes five days to check the application.",
            "How long does the bank take to approve the application?",
        ),
        (
            "The office needs four days to review travel permits.",
            "How long does the office take to review work permits?",
        ),
        (
            "The contract is valid for three business days.",
            "How many calendar days does the contract remain valid?",
        ),
        (
            "The team needed two hours to prepare the test.",
            "How long does the team take to complete the test?",
        ),
        (
            "The exam lasts two hours.",
            "How long does the exam break last?",
        ),
        (
            "A member may borrow bikes for a day at a time.",
            "How many days can a member borrow bikes per year?",
        ),
        (
            "The clinic loans crutches to Williams for a month.",
            "How long can William borrow crutches from the clinic?",
        ),
    ] {
        let result = answer(question, source);
        assert_eq!(result["status"], "no_match", "{question}: {result}");
        assert_eq!(result["sources"], json!([]));
    }
}

#[test]
fn match_time_and_location_in_the_right_tense() {
    for (question, yes, no) in [
        (
            "Where was the spring concert held?",
            "The spring concert took place at Moss Hall.",
            "The spring concert takes place at Moss Hall.",
        ),
        (
            "When did the science fair take place?",
            "The science fair was held on Thursday.",
            "The science fair will be held on Thursday.",
        ),
        (
            "What year was the junior club established?",
            "The junior club was founded in 1987.",
            "The junior club was founded on Tuesday.",
        ),
        (
            "Which day does the van depart?",
            "The van leaves on Thursdays.",
            "The van leaves at noon.",
        ),
        (
            "Where do I hand in tax forms?",
            "Submit tax forms at reception.",
            "Submit tax forms by noon.",
        ),
        (
            "When can I bring a camera to the club?",
            "The club accepts a camera on Tuesdays.",
            "The club accepts a camera on loan.",
        ),
        (
            "When is the blue court at the club reserved for children?",
            "The club sets aside the blue court for kids on Fridays.",
            "The club sets aside the red court for kids on Fridays.",
        ),
        (
            "How long does the store retain signed receipts?",
            "The store keeps signed receipts for six weeks in the office.",
            "The store keeps signed receipts for six weeks in winter.",
        ),
    ] {
        let result = answer(question, yes);
        assert_eq!(result["sources"][0]["text"], yes, "{question}: {result}");
        let result = answer(question, no);
        assert_eq!(result["status"], "no_match", "{question}: {result}");
    }
}

#[test]
fn do_not_count_the_object_as_an_actor() {
    for (q, yes, no) in [
        (
            "How many workers packed boxes?",
            "Eight workers packed boxes.",
            "Workers packed eight boxes.",
        ),
        (
            "How many hikers crossed streams?",
            "Four hikers crossed streams.",
            "Hikers crossed four streams.",
        ),
        (
            "How many local artists painted murals?",
            "Six local artists painted murals.",
            "Local artists painted six murals.",
        ),
    ] {
        let result = answer(q, yes);
        assert_eq!(result["sources"][0]["text"], yes, "{q}: {result}");
        assert_eq!(answer(q, no)["status"], "no_match", "{q}: {no}");
    }
}

#[test]
fn date_and_clock_qualifiers_are_part_of_the_claim() {
    let q = "How many nesting birds did the 2021 Marsh Bay census record?";
    let yes = "A 2021 census recorded 58 nesting birds at Marsh Bay.";
    assert_eq!(answer(q, yes)["sources"][0]["text"], yes);
    for no in [
        "A 2020 census recorded 58 nesting birds at Marsh Bay.",
        "A 2021 census recorded 58 nesting birds at Rocky Bay.",
        "A 2021 census recorded 58 nesting sites at Marsh Bay.",
    ] {
        assert_eq!(answer(q, no)["status"], "no_match", "{no}");
    }
    let q = "What time does the museum open?";
    let yes = "The museum opens at 9 a.m. daily.";
    assert_eq!(
        answer(q, &format!("{yes} Dogs are welcome."))["sources"][0]["text"],
        yes
    );
    assert_eq!(
        answer(q, "The museum opens at 9 a.m. if weather permits.")["status"],
        "no_match"
    );
    let end = "The museum opens at 10 a.m.";
    assert_eq!(
        answer(q, &format!("{end} Dogs are welcome."))["sources"][0]["text"],
        end
    );
}

#[test]
fn a_restricted_schedule_cannot_establish_a_general_one() {
    for text in [
        "The library opens at 9 a.m. daily for staff only.",
        "The library opens at 9 a.m. only for members.",
        "For staff only, the library opens at 9 a.m.",
        "The library opens at noon on Friday for children only.",
    ] {
        assert_eq!(
            answer("What time does the library open?", text)["status"],
            "no_match",
            "{text}"
        );
    }
}
