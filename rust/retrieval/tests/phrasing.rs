use local_intelligence_retrieval::{dispatch_with, Retrieval};
use serde_json::{json, Value};

fn answer(question: &str, text: &str) -> Value {
    let store = Retrieval::default();
    let run = |req: Value| dispatch_with(Some(&store), &req, "", None).unwrap();
    let handle = run(json!({"op":"rag.open","databasePath":":memory:"}));
    run(json!({"op":"rag.index","handle":handle,"id":"notice","text":text}));
    run(
        json!({"op":"rag.answer","handle":handle,"question":question,"answerMode":"strict","limit":1}),
    )
}

#[test]
fn rewordings_preserve_the_kind_of_answer_and_scope() {
    for (question, evidence, distractor) in [
        (
            "How long will the athletics office hold an unused uniform?",
            "The athletics office keeps unused uniforms for two months.",
            "The athletics office keeps damaged uniforms for two months.",
        ),
        (
            "How will my season pass be delivered?",
            "Season passes arrive by courier.",
            "Season passes arrive by Saturday.",
        ),
        (
            "How soon after an inspection do operators have to file safety reports?",
            "Operators must submit safety reports within three days of the inspection.",
            "Operators submitted safety reports within three days of the inspection.",
        ),
        (
            "Which ticket should I bring to collect my coat?",
            "Coat collection requires the numbered ticket.",
            "Coat collection requires a ticket.",
        ),
        (
            "When does the academy give out medals?",
            "The academy distributes medals in March.",
            "The academy collects medals in March.",
        ),
        (
            "How long should I let the dough rise before baking it?",
            "The dough needs two hours to rise before baking.",
            "The dough needs two hours to cool before baking.",
        ),
        (
            "How much travel allowance do visiting tutors get each month?",
            "Visiting tutors receive a monthly travel allowance of £30.",
            "Visiting tutors receive an annual travel allowance of £30.",
        ),
        (
            "What deposit do I need for a camping stove?",
            "Camping stoves require a deposit of £30.",
            "Camping stoves require a deposit before 30 September.",
        ),
        (
            "What time does the campus shuttle set off?",
            "The campus shuttle departs at 06:05.",
            "The campus shuttle arrives at 06:05.",
        ),
        (
            "How long before the wax is cool?",
            "The wax takes 30 minutes to cool.",
            "The wax takes 30 minutes to cool the mold.",
        ),
        (
            "How long until the mixture is ready?",
            "The mixture takes two hours to be ready.",
            "The mixture is ready to eat for two hours.",
        ),
        (
            "How long can students keep maps from the archive?",
            "The archive lends maps to students for two weeks.",
            "Students lend maps to the archive for two weeks.",
        ),
        (
            "How many grown-ups can ride in the rescue truck?",
            "The rescue truck seats four adults.",
            "The rescue truck seats four children plus adults.",
        ),
        (
            "Where is the youth orchestra playing on Sunday?",
            "The youth orchestra performs at the theatre on Sunday.",
            "The youth orchestra performs checks at the theatre on Sunday.",
        ),
        (
            "Who checks over the spare engines?",
            "The spare engines are inspected by a technician.",
            "The spare engines are inspected by Friday.",
        ),
        (
            "Could you remind me who picks up used uniforms after games?",
            "The coach collects used uniforms after games.",
            "The coach collects used uniforms before games.",
        ),
        (
            "Which night does the school band practise now?",
            "The school band has moved its rehearsal to Monday evenings.",
            "The school band has moved its rehearsal to Monday mornings.",
        ),
        (
            "Who signs off on grant extensions?",
            "The treasurer approves grant extensions.",
            "The treasurer requests grant extensions.",
        ),
        (
            "Who hands out replacement passes?",
            "Staff distribute replacement passes.",
            "Staff distribute temporary passes.",
        ),
        (
            "Why has the station opening been put off?",
            "An electrical fault delayed the opening of the station.",
            "The opening of the station was delayed until March.",
        ),
        (
            "How many people can sit down in the red carriage?",
            "The red carriage holds 25 seated passengers.",
            "The red carriage holds 25 standing passengers.",
        ),
        (
            "Where am I supposed to leave the scanner when I bring it back?",
            "Leave returned scanners at the counter.",
            "Leave damaged scanners at the counter.",
        ),
        (
            "When does the tunnel shut for drainage work?",
            "The tunnel will close for drainage repairs on Tuesday.",
            "The tunnel will close for paving repairs on Tuesday.",
        ),
        (
            "How long does the guided visit to the observatory take?",
            "The observatory tour lasts two hours.",
            "The self-guided observatory tour lasts two hours.",
        ),
        (
            "What color flags did the volunteers use for the trail?",
            "Volunteers marked the trail with red flags.",
            "Volunteers marked the red trail with flags.",
        ),
        (
            "How much did the auction bring in for flood relief?",
            "The auction raised $900 for flood relief.",
            "The auction costs $900 to run for flood relief.",
        ),
    ] {
        assert_eq!(
            answer(question, evidence)["answer"],
            format!("[1] {evidence}"),
            "{question}"
        );
        for text in [distractor.to_owned(), format!("[WITHHELD] {evidence}")] {
            let result = answer(question, &text);
            assert_eq!(result["status"], "no_match", "{question}: {text}");
            assert_eq!(result["sources"], json!([]));
        }
    }
}

#[test]
fn competing_values_and_unrelated_costs_are_not_proceeds() {
    for text in [
        "The race raised $22 for parks. The race raised $28 for parks.",
        "The race raised registration costs by $5 for parks.",
        "The race raised $30 entry fees for parks.",
        "The race raised registration costs to $20 for parks.",
        "The race raised funds for parks and costs $30 to enter.",
    ] {
        assert_eq!(
            answer("How much did the race bring in for parks?", text)["status"],
            "no_match",
            "{text}"
        );
    }
}

#[test]
fn alternative_constructions_cannot_hide_contradictions() {
    for (question, direct, conflicting) in [
        (
            "How many adults can ride in the rescue truck?",
            "Four adults can ride in the rescue truck.",
            "The rescue truck seats six adults.",
        ),
        (
            "How long can students keep maps from the archive?",
            "Students can keep maps from the archive for three weeks.",
            "The archive lends maps to students for two weeks.",
        ),
    ] {
        assert_eq!(answer(question, direct)["status"], "ok");
        let both = format!("{direct} {conflicting}");
        assert_eq!(answer(question, &both)["status"], "no_match");
    }
}

#[test]
fn answer_roles_and_conditions_survive_rewording() {
    for (question, evidence, near_miss) in [
        (
            "How long can I borrow a camera from the film club?",
            "The film club lends cameras for four days.",
            "The film club lends cameras to students for four days.",
        ),
        (
            "How many tripods can a team borrow at a time?",
            "Each team can borrow two tripods at once.",
            "Each team can borrow two tripods per month.",
        ),
        (
            "How late can I use the music room on a Tuesday?",
            "The music room closes at seven on weekdays.",
            "The music room closes at seven on weekends.",
        ),
        (
            "What happens to jackets that nobody collects?",
            "Unclaimed jackets are donated to the shelter.",
            "Unclaimed bags are donated to the jacket shelter.",
        ),
        (
            "How can I place a flower order with Hill Farm?",
            "Hill Farm accepts flower orders by phone.",
            "Hill Farm accepts flower orders by Friday.",
        ),
        (
            "How should I put the clean trays away?",
            "Stack clean trays upright on the shelf.",
            "Stack used trays upright on the clean shelf.",
        ),
        (
            "Which entrance should a courier use at the clinic?",
            "Use the rear gate for deliveries to the clinic.",
            "Use the rear gate for deliveries from the clinic.",
        ),
        (
            "What kind of nuts go into the cherry cake?",
            "The cherry cake contains hazel nuts.",
            "The cherry cake contains some nuts.",
        ),
        (
            "How many people work together to assess a claim?",
            "The audit team reviews claims in pairs.",
            "The audit team reviews claims in April.",
        ),
        (
            "What kind of payment will the shop outside accept?",
            "We take cards only at the outdoor shop.",
            "We take complaints about cards at the outdoor shop.",
        ),
        (
            "Who should I notify about missed deliveries?",
            "Missed deliveries must be reported to the area supervisor.",
            "Missed deliveries must be reported to the online portal.",
        ),
        (
            "When should I cover the plants if it's cold?",
            "Cover the plants before sunset in cold weather.",
            "Cover the plants before sunset in warm weather.",
        ),
        (
            "Where in the depot can I find the communal bikes?",
            "The depot keeps shared bikes near the stairs.",
            "The depot keeps private bikes near the stairs.",
        ),
    ] {
        let result = answer(question, evidence);
        assert_eq!(
            result["sources"][0]["text"], evidence,
            "{question} {result}"
        );
        let rejected = answer(question, near_miss);
        assert_eq!(rejected["status"], "no_match", "{question} {rejected}");
    }
}

#[test]
fn competing_closing_times_are_ambiguous() {
    let q = "How late can I use the pool on a Friday?";
    let first = "The pool closes at 17:30 on weekdays.";
    let second = "The pool closes at 18:00 on Fridays.";
    for clause in [first, second] {
        assert_eq!(answer(q, clause)["sources"][0]["text"], clause);
    }
    assert_eq!(
        answer(q, &format!("{first} {second}"))["status"],
        "no_match"
    );
}

#[test]
fn inflections_do_not_erase_the_actor_or_time_constraint() {
    for (question, evidence, opposite) in [
        (
            "How often are the bike racks emptied in winter?",
            "Our staff empties bike racks weekly in winter.",
            "Our staff empties bike racks weekly in summer.",
        ),
        (
            "How long can students keep a borrowed microscope?",
            "Students may borrow microscopes for two days.",
            "Staff may borrow microscopes for two days from students.",
        ),
        (
            "Where can families watch the masks being packed?",
            "Families can see the masks from the balcony during packing.",
            "Families can see the packed masks from the balcony during lunch.",
        ),
        (
            "How late in the afternoon can guests park at the lodge?",
            "Guests can park beside the lodge until four in the afternoon.",
            "Guests can park beside the lodge from four in the afternoon.",
        ),
        (
            "Where do the survey records belong?",
            "Store survey records in the green cabinet.",
            "Review survey records in the green cabinet.",
        ),
        (
            "Who is the corner desk at the office reserved for?",
            "The office keeps a corner desk free for visitors with appointments.",
            "The office keeps a corner desk free for printing tickets.",
        ),
    ] {
        let result = answer(question, evidence);
        assert_eq!(
            result["sources"][0]["text"], evidence,
            "{question} {result}"
        );
        let rejected = answer(question, opposite);
        assert_eq!(rejected["status"], "no_match", "{question} {rejected}");
    }
}

#[test]
fn intervals_and_payments_are_bound_to_their_transaction() {
    for (question, evidence, opposite) in [
        (
            "What's the deadline for ordering the starter kits?",
            "The office takes orders for starter kits until Friday.",
            "The office stores orders for starter kits until Friday.",
        ),
        (
            "What's the cutoff for course applications?",
            "The college accepts course applications until 15:00.",
            "The college accepts course applications from 15:00.",
        ),
        (
            "How long can I keep a pass from the guild?",
            "Members of the guild may borrow a pass for two weeks.",
            "Members of the club may borrow a guild pass for two weeks.",
        ),
        (
            "How long is one reservation slot in the academy's hall?",
            "The academy reserves the hall in forty-minute intervals.",
            "The academy reserves the hall in forty minutes.",
        ),
        (
            "When is the group's toy sale?",
            "The group sells toys every Monday.",
            "The group buys toys every Monday.",
        ),
        (
            "When is the academy's uniform sale?",
            "The academy sells uniforms every Thursday.",
            "The company sells uniforms to the academy every Thursday.",
        ),
        (
            "How much does the depot give back for an intact crate?",
            "The depot gives customers £4 for each intact crate they bring back.",
            "The depot gives a £4 voucher for each intact crate they bring back.",
        ),
        (
            "How much does the station give back for a damaged pass?",
            "The station refunds £9 for a damaged pass.",
            "Travellers give the station £9 for each damaged pass they bring back.",
        ),
    ] {
        let result = answer(question, evidence);
        assert_eq!(
            result["sources"][0]["text"], evidence,
            "{question} {result}"
        );
        let rejected = answer(question, opposite);
        assert_eq!(rejected["status"], "no_match", "{question} {rejected}");
    }
}

#[test]
fn recipient_questions_preserve_source_object_and_transfer_type() {
    let q = "Which organizations can borrow instruments from the academy?";
    let yes = "The academy lends instruments to local clubs for a small fee.";
    assert_eq!(answer(q, yes)["sources"][0]["text"], yes);
    for no in [
        "Local clubs lend instruments to the academy.",
        "The academy lends instruments to teachers.",
        "The academy lends instruments to local club members.",
        "The academy donates instruments to clubs.",
        "The academy lends music stands to local clubs.",
        "The academy lends instruments to clubs only if they have insurance.",
        "The academy lends instruments to clubs. The academy lends instruments to colleges.",
    ] {
        assert_eq!(answer(q, no)["status"], "no_match", "{no}");
    }
    let q = "Who receives spare coats from the shelter?";
    let yes = "The shelter shares surplus coats with the outreach team.";
    assert_eq!(answer(q, yes)["sources"][0]["text"], yes);
    for no in [
        "The shelter shares surplus coats with them.",
        "The shelter donates surplus coats to raise money.",
        "The shelter shares surplus coats with the outreach team instead of the clinic.",
        "The shelter lends spare coats to the outreach team.",
    ] {
        assert_eq!(answer(q, no)["status"], "no_match", "{no}");
    }
}

#[test]
fn common_paraphrases_do_not_hide_missing_evidence() {
    for (question, evidence, opposite) in [
        (
            "Why did the club relocate the flag?",
            "The club moved the flag to avoid damage.",
            "The club moved the flag to the storage room.",
        ),
        (
            "What unit does the tailor use to price ribbon?",
            "The tailor charges for ribbon by the yard.",
            "The tailor charges for ribbon by the entrance.",
        ),
        (
            "How will the dealer let me know my order is ready?",
            "The dealer sends an email when your order is ready.",
            "The warehouse sends the dealer an email when your order is ready.",
        ),
        (
            "What comes with the course price?",
            "The course fee includes printed notes.",
            "The registration fee includes the course price.",
        ),
        (
            "Which way should I turn the dial?",
            "Turn the dial counterclockwise.",
            "Turn the dial carefully.",
        ),
        (
            "How long after buying a sealed kit can I swap it?",
            "You can exchange an unopened kit within three weeks of purchase.",
            "You can exchange an opened kit within three weeks of purchase.",
        ),
        (
            "Where are the studio’s sketchbooks now?",
            "The studio has moved the sketchbooks to the red cabinet.",
            "The studio previously kept the sketchbooks in the red cabinet.",
        ),
        (
            "How long can the final train wait for the tram connection?",
            "The last train waits for the connecting tram for four minutes.",
            "The first train waits for the connecting tram for four minutes.",
        ),
    ] {
        let result = answer(question, evidence);
        assert_eq!(
            result["sources"][0]["text"], evidence,
            "{question} {result}"
        );
        let rejected = answer(question, opposite);
        assert_eq!(rejected["status"], "no_match", "{question} {rejected}");
    }
}

#[test]
fn storage_and_service_require_the_named_item_and_venue() {
    for (question, evidence, other) in [
        (
            "Where does the bookshop keep extra chairs?",
            "The bookshop stores spare chairs behind the counter.",
            "The bookshop stores broken chairs behind the counter.",
        ),
        (
            "Where is lunch served at the lodge?",
            "The lodge serves lunch in the courtyard.",
            "The lodge serves supper in the courtyard.",
        ),
    ] {
        assert_eq!(answer(question, evidence)["sources"][0]["text"], evidence);
        assert_eq!(answer(question, other)["status"], "no_match");
    }
}

#[test]
fn inverse_predicates_bind_parties_before_supplying_a_value() {
    for (q, yes, no) in [
        (
            "Where can I obtain a key for the cabinets at Ridge Gym?",
            "Ridge Gym issues cabinet keys at the front desk.",
            "Ridge Gym collects cabinet keys at the front desk.",
        ),
        (
            "Where should I hand in blankets at River House?",
            "River House accepts blankets in the lobby.",
            "River House distributes blankets in the lobby.",
        ),
        (
            "Where did the diver discover the gold ring?",
            "The diver found a gold ring under the pier.",
            "The diver found a gold watch under the pier.",
        ),
        (
            "Who should staff contact about missing badges?",
            "Staff report missing badges to the security officer.",
            "Staff report missing badges to avoid a fine.",
        ),
        (
            "What file format does the publisher accept for invoices?",
            "The publisher accepts invoices in CSV format.",
            "The publisher accepts invoices in the required format.",
        ),
        (
            "How much do editors earn for a manuscript?",
            "The agency pays editors £150 for each manuscript.",
            "The agency pays proofreaders £150 for each manuscript.",
        ),
        (
            "When can I donate towels to the clinic?",
            "The clinic accepts towel donations on Fridays.",
            "The clinic accepts bedding donations on Fridays.",
        ),
    ] {
        let citation = answer(q, yes);
        assert_eq!(citation["sources"][0]["text"], yes, "{q} {citation}");
        let rejected = answer(q, no);
        assert_eq!(rejected["status"], "no_match", "{q} {rejected}");
    }
}

#[test]
fn intervals_and_endpoints_are_distinct_from_deadlines() {
    for (q, yes, no) in [
        (
            "How long does the studio take to restore a painting?",
            "The studio needs two working days to restore a painting.",
            "The studio needs a painting within two working days to restore it.",
        ),
        (
            "How long can readers keep a borrowed atlas?",
            "Readers can borrow an atlas for a fortnight.",
            "Readers can borrow an atlas on Thursdays.",
        ),
        (
            "When does the gallery stop selling passes?",
            "The gallery sells passes until dusk.",
            "The gallery sells passes from dusk.",
        ),
        (
            "When does the bus leave Avon?",
            "The bus leaves Avon on Saturdays.",
            "The bus leaves Avon with Saturday tickets.",
        ),
        (
            "How many medals can a school request at once?",
            "Schools may request six medals at a time.",
            "Schools may request six medals per term.",
        ),
    ] {
        let citation = answer(q, yes);
        assert_eq!(citation["sources"][0]["text"], yes, "{q} {citation}");
        let rejected = answer(q, no);
        assert_eq!(rejected["status"], "no_match", "{q} {rejected}");
    }
}

#[test]
fn transfers_and_approval_keep_both_parties_and_restrictions() {
    for (question, supported, unrelated) in [
        (
            "When does the brewery send bottles to the restaurant?",
            "The brewery sends bottles to the restaurant on Wednesdays.",
            "The restaurant sends bottles back to the brewery on Wednesdays.",
        ),
        (
            "When does the restaurant return the bottles?",
            "The restaurant sends bottles back to the brewery on Wednesdays.",
            "The restaurant sends bottles to the brewery on Wednesdays.",
        ),
        (
            "Where will the nursery sell its plants?",
            "The nursery moved its plant sale to the main field.",
            "The nursery moved its plant sale to the weekend.",
        ),
        (
            "Who covers the cost of the additional Tuesday shift?",
            "The council pays for the extra shift on Tuesdays.",
            "The council pays for the extra shift on Thursdays.",
        ),
        (
            "Who must approve the invitations before mailing?",
            "The secretary must obtain approval from the director before mailing invitations.",
            "The secretary must obtain approval from the director before designing invitations.",
        ),
        (
            "When is the bicycle deposit returned?",
            "Riders get the deposit back when they return the bicycle.",
            "Riders get the deposit back when they return the helmet.",
        ),
    ] {
        let citation = answer(question, supported);
        assert_eq!(
            citation["sources"][0]["text"], supported,
            "{question} {citation}"
        );
        let rejected = answer(question, unrelated);
        assert_eq!(rejected["status"], "no_match", "{question} {rejected}");
    }
}

#[test]
fn site_selections_bind_provider_item_and_distinctive_place() {
    for (question, supported, unrelated) in [
        (
            "Which shelf holds the theatre's sound equipment?",
            "The theatre keeps sound equipment on the top shelf.",
            "The theatre keeps lighting equipment on the top shelf.",
        ),
        (
            "Which drawer contains the workshop’s brass screws?",
            "The blue drawer contains the workshop's brass screws.",
            "The workshop stores brass screws in the drawer.",
        ),
        (
            "Which counters accept returns at the store?",
            "The store accepts returns at the west counters.",
            "The store accepts returns at the specified counters.",
        ),
        (
            "Which gate accepts tickets at the arena?",
            "Gate four accepts tickets at the arena.",
            "The arena accepts tickets at the west desk near the gate.",
        ),
        (
            "Which slot should I use for badges on the reader?",
            "The reader takes badges through the lower slot.",
            "The scanner takes badges through the lower slot.",
        ),
        (
            "Where at the marina can I hire a kayak?",
            "The marina rents kayaks by the day from the boat shed.",
            "The marina rents kayaks from the supplier.",
        ),
        (
            "Where in the museum can I borrow headphones?",
            "The museum lends headphones at the tour desk.",
            "The museum borrows headphones from the tour desk.",
        ),
        (
            "Which drawer holds the lab's sample trays?",
            "The lab stores sample trays in the upper drawer.",
            "The lab stores drawer labels in the upper sample trays.",
        ),
        (
            "Where in the cabinet do we store the maps?",
            "The maps are stored in the bottom drawer of the cabinet.",
            "The maps are stored in the bottom drawer of the desk.",
        ),
        (
            "Where does the morning yoga group meet?",
            "The morning yoga class meets in the main hall.",
            "The evening yoga class meets in the main hall.",
        ),
    ] {
        let citation = answer(question, supported);
        assert_eq!(
            citation["sources"][0]["text"], supported,
            "{question} {citation}"
        );
        let rejected = answer(question, unrelated);
        assert_eq!(rejected["status"], "no_match", "{question} {rejected}");
    }
}

#[test]
fn event_slots_preserve_actors_dates_conditions_and_objects() {
    for (question, supported, unrelated) in [
        (
            "When does the courier collect parcels from the driver?",
            "The courier collects parcels from the driver on Tuesdays.",
            "The driver collects parcels from the courier on Tuesdays.",
        ),
        (
            "Where is the sailing team gathering for the briefing on Sunday?",
            "The sailing team will meet beside the pier for Sunday's briefing.",
            "The sailing team will meet beside the pier for Monday's briefing.",
        ),
        (
            "Where did the manager put the extra key?",
            "The manager left a spare key in the grey safe.",
            "The assistant left a spare key in the manager's safe.",
        ),
        (
            "Where do new employees pick up their uniforms on Friday?",
            "New recruits collect their uniforms from the front office on Friday.",
            "New recruits collect their uniforms from the front office on Thursday.",
        ),
        (
            "Where can visitors drop off old clothes?",
            "Visitors can put old clothes in the collection basket.",
            "Visitors can put new clothes in the collection basket.",
        ),
        (
            "Where do volunteers record lost pets?",
            "Volunteers log every lost pet in the register.",
            "Volunteers log every recovered pet in the register.",
        ),
        (
            "Who records missing orders?",
            "The service manager logs every missing order.",
            "The service manager logs every damaged order.",
        ),
        (
            "When does the centre shut two hours earlier than usual?",
            "The centre closes two hours early on Fridays.",
            "The centre closes three hours early on Fridays.",
        ),
        (
            "When does the board send out its newsletter?",
            "The board circulates a newsletter every Wednesday.",
            "The board circulates an invoice every Wednesday.",
        ),
        (
            "What should learners take to the dance class on Thursday?",
            "Learners should bring a mat to Thursday's dance lesson.",
            "Learners should bring a mat to Friday's dance lesson.",
        ),
        (
            "Where is the concert held if snow is expected?",
            "The concert moves into the auditorium when snow is forecast.",
            "The concert moves into the auditorium when hail is forecast.",
        ),
        (
            "How long can senior members borrow a laptop from the library?",
            "The library lends laptops to senior members for a semester.",
            "The library lends laptops to junior members for a semester.",
        ),
    ] {
        let citation = answer(question, supported);
        assert_eq!(
            citation["sources"][0]["text"], supported,
            "{question} {citation}"
        );
        let rejected = answer(question, unrelated);
        assert_eq!(rejected["status"], "no_match", "{question} {rejected}");
    }
}

#[test]
fn unsupported_events_do_not_supply_slots_via_fallback() {
    for (question, unsupported) in [
        (
            "Where does the band meet?",
            "The band meets at the end of the week.",
        ),
        (
            "When does the band meet?",
            "The band meets at the hall to discuss Sunday events.",
        ),
        (
            "Where did the porter put the suitcase?",
            "The porter puts the suitcase in the hall every day.",
        ),
        ("Who records damaged goods?", "Nobody logs damaged goods."),
        (
            "Who records damaged goods?",
            "The manager denies that the clerk logs damaged goods.",
        ),
        (
            "Who records damaged goods?",
            "The manager doubts the clerk logs damaged goods.",
        ),
        (
            "Where did the porter put the suitcase?",
            "The porter can leave a suitcase in the hall.",
        ),
        (
            "Where did the porter put the suitcase?",
            "The porter will place a suitcase in the hall.",
        ),
        (
            "Where did the porter put the suitcase?",
            "The porter left a suitcase in the hope of recovering it.",
        ),
        (
            "Where do tenants drop off keys?",
            "Tenants can put keys in the wrong place.",
        ),
        (
            "What should workers bring to orientation?",
            "Workers can bring a phone to orientation.",
        ),
        (
            "What should workers bring to orientation?",
            "Workers should bring a phone to orientation on Friday.",
        ),
        (
            "Where does the orchestra gather?",
            "The orchestra meets at the end of the year.",
        ),
        (
            "Where does the orchestra gather?",
            "The orchestra meets at the beginning of each week.",
        ),
        (
            "When does the orchestra gather?",
            "The orchestra meets at the museum to review Monday schedules.",
        ),
        (
            "Which drawer holds the baker's spare gloves?",
            "The baker stores spare gloves in the wrong drawer.",
        ),
    ] {
        let rejected = answer(question, unsupported);
        assert_eq!(rejected["status"], "no_match", "{question} {rejected}");
    }
}
