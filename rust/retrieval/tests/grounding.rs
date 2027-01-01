use local_intelligence_retrieval::{dispatch_with, Hybrid, Retrieval};
use serde_json::{json, Value};

const TEXT: &str = "The service agreement expires on 30 June 2027. The renewal fee is £450.50.";

fn fixture() -> (Retrieval, Value) {
    let store = Retrieval::default();
    let handle = dispatch_with(
        Some(&store),
        &json!({"op":"rag.open","databasePath":":memory:"}),
        "",
        None,
    )
    .unwrap();
    (store, handle)
}

#[test]
fn quote_only_the_matching_sentence_or_abstain() {
    let (store, handle) = fixture();
    let call = |mut req: Value| {
        req["handle"] = handle.clone();
        dispatch_with(Some(&store), &req, "", None).unwrap()
    };
    call(json!({"op":"rag.index","id":"agreement","metadata":{"page":2},"text":TEXT}));
    let ask =
        |question: &str| call(json!({"op":"rag.answer","answerMode":"strict","question":question}));
    let answer = ask("When does the service agreement expire?");
    assert_eq!(
        answer["answer"],
        "[1] The service agreement expires on 30 June 2027."
    );
    assert_eq!(answer["grounding"]["reason"], "supported");
    let source = &answer["sources"][0];
    assert_eq!(source["id"], "agreement");
    assert_eq!(source["metadata"]["page"], 2);
    assert_eq!(source["chunk"], 0);
    assert!(TEXT.contains(source["text"].as_str().unwrap()));
    assert_eq!(
        ask("How much is the renewal fee?")["answer"],
        "[1] The renewal fee is £450.50."
    );
    for q in [
        "What is the early termination fee in the service agreement?",
        "How long is the notice period for ending the service agreement?",
        "When does the renewal fee expire?",
        "Who won the World Cup?",
        "What is it?",
    ] {
        assert_eq!(
            ask(q),
            json!({"status":"no_match","answer":null,"sources":[],
            "grounding":{"reason":"insufficient_evidence"}})
        );
    }
    call(
        json!({"op":"rag.index","id":"agreement","text":"The agreement expires on [REDACTED]. The renewal fee is £525."}),
    );
    let masked = ask("When does the agreement expire?");
    assert_eq!(masked["grounding"]["reason"], "masked");
    assert_eq!(masked["sources"], json!([]));
    assert_eq!(masked["answer"], Value::Null);
    assert_eq!(
        ask("Renewal fee?")["answer"],
        "[1] The renewal fee is £525."
    );
}

#[test]
fn skip_headings_and_preserve_complete_unicode_quotes() {
    let (store, handle) = fixture();
    let run = |req: Value| dispatch_with(Some(&store), &req, "", None);
    let fact = "🌱 Admission is €15.";
    for (id, text) in [("a", "Admission"), ("b", "Admission?"), ("c", fact)] {
        run(json!({"op":"rag.index","handle":handle,"id":id,"text":text})).unwrap();
    }
    let mut query = json!({"op":"rag.answer","handle":handle,"question":"Admission?",
        "answerMode":"strict","limit":1,"maxContextChars":fact.chars().count()});
    let good = run(query.clone()).unwrap();
    assert_eq!(good["sources"][0]["id"], "c");
    assert_eq!(good["answer"], format!("[1] {fact}"));
    query["maxContextChars"] = json!(fact.chars().count() - 1);
    let short = run(query.clone()).unwrap();
    assert_eq!(short["grounding"]["reason"], "context_too_small");
    assert_eq!(short["answer"], Value::Null);
    query["limit"] = json!(33);
    assert!(run(query.clone()).is_err());
    query["limit"] = json!(1);
    for mode in [Value::Null, json!("stric"), json!(false)] {
        query["answerMode"] = mode;
        assert!(run(query.clone()).is_err());
    }
    query["answerMode"] = json!("strict");
    query["op"] = json!("rag.retrieve");
    assert!(run(query).is_err());
}

#[test]
fn even_a_perfect_embedding_score_requires_textual_evidence() {
    let (store, handle) = fixture();
    let mut encoder = Hybrid {
        fingerprint: "same",
        embed: &mut |_| Ok(vec![1., 0.]),
        rerank: true,
    };
    let mut run = |req: Value| dispatch_with(Some(&store), &req, "", Some(&mut encoder)).unwrap();
    run(json!({"op":"rag.index","handle":handle,"id":"a","text":TEXT}));
    let mut query = json!({"op":"rag.answer","handle":handle,"question":"Cancellation fee?"});
    assert_eq!(run(query.clone())["status"], "ok");
    query["answerMode"] = json!("strict");
    assert_eq!(run(query.clone())["status"], "no_match");
    query["question"] = json!("Renewal fee?");
    assert_eq!(run(query)["status"], "ok");
}

#[test]
fn time_and_quantity_questions_require_details_in_the_same_quote() {
    let (store, handle) = fixture();
    let run = |req: Value| dispatch_with(Some(&store), &req, "", None).unwrap();
    let ask = |question: &str| {
        run(json!({"op":"rag.answer","handle":handle,"question":question,"answerMode":"strict"}))
    };
    run(json!({"op":"rag.index","handle":handle,"id":"a",
        "text":"The agreement expires automatically. The renewal fee is unknown. The notice period is short."}));
    for question in [
        "When does the agreement expire?",
        "How much is the renewal fee?",
        "What is the renewal fee?",
        "How long is the notice period?",
    ] {
        assert_eq!(ask(question)["status"], "no_match");
    }
    run(json!({"op":"rag.index","handle":handle,"id":"b",
        "text":"The notice period is 30 days. Bicycles travel free on weekend trains."}));
    assert_eq!(
        ask("How long is the notice period?")["answer"],
        "[1] The notice period is 30 days."
    );
    assert_eq!(
        ask("When do bicycles travel free?")["answer"],
        "[1] Bicycles travel free on weekend trains."
    );
}

#[test]
fn strict_requires_the_requested_kind_of_detail() {
    let (store, handle) = fixture();
    let run = |req: Value| dispatch_with(Some(&store), &req, "", None).unwrap();
    let check = |question: &str, text: &str, supported: bool| {
        run(json!({"op":"rag.index","handle":handle,"id":"doc","text":text}));
        let result = run(json!({"op":"rag.answer","handle":handle,
            "question":question,"answerMode":"strict"}));
        if supported {
            assert_eq!(result["answer"], format!("[1] {text}"), "{question}");
        } else {
            assert_eq!(result["status"], "no_match", "{question}: {text}");
            assert!(result["answer"].is_null());
            assert_eq!(result["sources"], json!([]));
        }
    };
    for question in ["How much is the renewal fee?", "What is the renewal fee?"] {
        for text in [
            "The renewal fee is due in 30 days.",
            "The renewal fee is reviewed in 2027.",
            "See page 5 for the renewal fee.",
            "The renewal fee is still pending.",
            "The renewal fee is 30 days overdue.",
            "The renewal fee is due in June, and a guidebook costs £10.",
            "The guidebook costs £10 but the renewal fee is pending.",
        ] {
            check(question, text, false);
        }
        for text in [
            "The renewal fee is £450.50.",
            "The renewal fee is 300 USD.",
            "The renewal fee is waived.",
            "Renewal fee: 125",
            "The renewal fee is £2,500 and a guidebook costs £10.",
            "The renewal fee is 125 dollars.",
        ] {
            check(question, text, true);
        }
    }
    let seats = "How many seats does the reading room contain?";
    for text in [
        "The reading room contains seats near exit 5.",
        "The reading room contains seats, while the hall contains 45 benches.",
        "The reading room contains seats on platform 8.",
    ] {
        check(seats, text, false);
    }
    check(
        seats,
        "The reading room contains 12 seats near exit 5.",
        true,
    );
    let when = "When does the agreement expire?";
    for text in [
        "The agreement may expire automatically.",
        "The agreement expires: see section 13.",
        "The agreement worth $4500 expires automatically.",
    ] {
        check(when, text, false);
    }
    for text in [
        "The agreement expires at 09:30.",
        "The agreement expires in May.",
        "The agreement expires on 2027-06-30.",
        "The agreement expires in 30 days.",
    ] {
        check(when, text, true);
    }
    check(
        "How long is the notice period?",
        "Section 5 defines the notice period in days.",
        false,
    );
    check(
        "How long is the notice period?",
        "The notice period is two weeks.",
        true,
    );
    check(
        "How many users does plan 2 support?",
        "Plan 2 supports registered users.",
        false,
    );
    check(
        "How many users does plan 2 support?",
        "Plan 2 supports 50 users.",
        true,
    );
}

#[test]
fn incompatible_claims_override_display_limits() {
    let (store, handle) = fixture();
    let run = |req: Value| dispatch_with(Some(&store), &req, "", None).unwrap();
    let set = |id: &str, text: &str| {
        run(json!({"op":"rag.index","handle":handle,"id":id,"text":text}));
    };
    let ask = |question: &str| {
        run(json!({"op":"rag.answer","handle":handle,
        "question":question,"answerMode":"strict","limit":1,"maxContextChars":48}))
    };
    set("a", "The repair fee is £50.");
    set("b", "The repair fee is £50.");
    assert_eq!(ask("What is the repair fee?")["status"], "ok");
    set("b", "The repair fee is £75.");
    let blocked = ask("What is the repair fee?");
    assert_eq!(blocked["status"], "no_match");
    assert!(blocked["answer"].is_null());
    assert_eq!(blocked["sources"], json!([]));
    set("a", "The repair fee is £50. The repair fee is waived.");
    set("b", "The repair deposit is £75.");
    assert_eq!(ask("What is the repair fee?")["status"], "no_match");
    set(
        "a",
        "The repair centre opens at 10:00. The repair centre opens at 14:00.",
    );
    assert_eq!(
        ask("When does the repair centre open?")["status"],
        "no_match"
    );
    set(
        "a",
        "The permit will allow deliveries. The permit will not allow deliveries.",
    );
    assert_eq!(
        ask("Does the permit allow deliveries?")["status"],
        "no_match"
    );
    set("a", "The repair fee is £50. The delivery fee is £75.");
    assert_eq!(ask("What is the repair fee?")["status"], "ok");
    set("a", "Our library accepts donations.");
    set("b", "Our library does not accept donations.");
    assert_eq!(
        ask("Does our library accept donations?")["status"],
        "no_match"
    );
    set("a", "Our library accepts donations on Tuesdays.");
    assert_eq!(ask("Does our library accept donations?")["status"], "ok");
    set("a", "Extra luggage costs $42.");
    set("b", "A charge of 42 USD applies to extra luggage.");
    assert_eq!(ask("How much does extra luggage cost?")["status"], "ok");
    set("b", "A charge of $25 applies to extra luggage.");
    assert_eq!(
        ask("How much does extra luggage cost?")["status"],
        "no_match"
    );
    set("b", "A charge of $25 applies to extra seats.");
    assert_eq!(ask("How much does extra luggage cost?")["status"], "ok");
    set("a", "The repair fee is £50.");
    set("b", "Repair fee is £95.");
    assert_eq!(ask("What is the repair fee?")["status"], "no_match");
    set(
        "a",
        "The site director is [ R E D A C T E D ]. The passcode is * * *.",
    );
    assert_eq!(
        ask("Who is the site director?")["grounding"]["reason"],
        "masked"
    );
    assert_eq!(
        ask("What is the passcode?")["grounding"]["reason"],
        "masked"
    );
}

#[test]
fn noisy_subjects_can_match_but_numbers_and_people_are_never_guessed() {
    let (store, handle) = fixture();
    let run = |req: Value| dispatch_with(Some(&store), &req, "", None).unwrap();
    let ask = |question: &str| {
        run(json!({"op":"rag.answer","handle":handle,"question":question,"answerMode":"strict"}))
    };
    let replace = |text: &str| {
        run(
            json!({"op":"rag.index","handle":handle,"id":"scan","text":text,"metadata":{"page":3}}),
        );
    };
    for text in [
        "The c0llection point opens at 07:20.",
        "The collection po int opens at 07:20.",
        "The collec-\ntion point opens at 07:20.",
    ] {
        replace(text);
        let reply = ask("What time does the collection point open?");
        assert_eq!(reply["sources"][0]["text"], text);
        assert_eq!(reply["sources"][0]["metadata"]["page"], 3);
        assert_eq!(reply["answer"], format!("[1] {text}"));
        assert_eq!(
            ask("When does the collection point close?")["status"],
            "no_match"
        );
    }
    for text in [
        "The collection point opens at 07:2O.",
        "The collection point opens on Thursdays.",
        "The collection point opens at [ R E D A C T E D ].",
        "The correction point opens at 07:20.",
    ] {
        replace(text);
        assert_eq!(
            ask("What time does the collection point open?")["status"],
            "no_match",
            "{text}"
        );
    }
    for text in [
        "The solar arrays are insp ected every weekend.",
        "The solar arrays are inspected by Friday.",
    ] {
        replace(text);
        assert_eq!(
            ask("Who inspects the solar arrays?")["status"],
            "no_match",
            "{text}"
        );
    }
    replace("The solar arrays are inspected by Park Services.");
    assert_eq!(ask("Who inspects the solar arrays?")["status"], "ok");
}

#[test]
fn a_scope_label_cannot_be_dropped_as_an_article() {
    let (store, handle) = fixture();
    let run = |req: Value| dispatch_with(Some(&store), &req, "", None).unwrap();
    let ask = |question: &str| {
        run(
            json!({"op":"rag.answer","handle":handle,"question":question,"answerMode":"strict","limit":1}),
        )
    };
    let a = "The service fee for Tier A is $90.";
    let b = "For Tier B the service fee is $115.";
    for (id, text) in [("second", b), ("first", a)] {
        run(json!({"op":"rag.index","handle":handle,"id":id,"text":text}));
    }
    assert_eq!(ask("How much is the service fee?")["status"], "no_match");
    assert_eq!(
        ask("What is the Tier A service fee?")["sources"][0]["text"],
        a
    );
    assert_eq!(
        ask("What is the Tier B service fee?")["sources"][0]["text"],
        b
    );
    assert_eq!(ask("What is the Tier C service fee?")["status"], "no_match");
}

#[test]
fn multilingual_question_phrases_keep_subjects_and_exact_evidence() {
    let (store, handle) = fixture();
    let run = |req: Value| dispatch_with(Some(&store), &req, "", None).unwrap();
    let ask = |question: &str| {
        run(json!({"op":"rag.answer","handle":handle,"question":question,"answerMode":"strict"}))
    };
    for (question, text, unrelated) in [
        (
            "À quelle heure ouvre le café ?",
            "Le café ouvre à 06:45.",
            "À quelle heure ouvre le bureau ?",
        ),
        (
            "Quand commence le marché ?",
            "Le marché commence le 8 février.",
            "Quand ferme le marché ?",
        ),
        (
            "¿Cuándo termina el trimestre?",
            "El trimestre termina el 22 de abril.",
            "¿Cuándo empieza el trimestre?",
        ),
        (
            "¿Dónde está la caja?",
            "La caja está en el almacén.",
            "¿Cuánto cuesta la caja?",
        ),
        (
            "Wann beginnt die Messe?",
            "Die Messe beginnt am Freitag.",
            "Wann endet die Messe?",
        ),
        (
            "予約は何時に終わりますか？",
            "予約は午後六時に終わります。",
            "予約は何時に始まりますか？",
        ),
        ("发车时间是几点？", "发车时间为七点。", "到达时间是几点？"),
    ] {
        run(json!({"op":"rag.index","handle":handle,"id":"text","text":text}));
        let answer = ask(question);
        assert_eq!(answer["sources"][0]["text"], text, "{question}");
        assert_eq!(ask(unrelated)["status"], "no_match", "{unrelated}");
    }
}

#[test]
fn incidental_values_and_missing_fields_do_not_support_an_answer() {
    let (store, handle) = fixture();
    let run = |req: Value| dispatch_with(Some(&store), &req, "", None).unwrap();
    for (question, positive, distractor) in [
        (
            "How many workers use the warehouse?",
            "Twelve workers use the warehouse.",
            "Workers use the warehouse 5 days a week.",
        ),
        (
            "What is the bicycle lock code?",
            "Bicycle lock code: Q-183.",
            "The bicycle lock code will be emailed.",
        ),
        (
            "What is the order number?",
            "The order number is A124.",
            "The order number is printed on the receipt.",
        ),
        (
            "What is the registration date?",
            "The registration date is 8 January.",
            "The registration date is mandatory.",
        ),
        (
            "How much is the registration fee?",
            "The registration fee is $35.",
            "The registration fee notice mentions a $10 voucher.",
        ),
        (
            "What is the subscription price?",
            "The subscription price is €100.",
            "The subscription price is not €100.",
        ),
        (
            "How long is the support period?",
            "The support period is two years.",
            "The support period used to be two years.",
        ),
        (
            "Where is the collections office?",
            "The collections office is near the stairs.",
            "Apply for your pass at the collections office.",
        ),
        (
            "Which clinic opens on Sunday?",
            "The East clinic opens on Sunday.",
            "The clinic opens on Sunday at 8 AM.",
        ),
        (
            "What color is the power switch?",
            "The power switch is green.",
            "The red manual describes the power switch.",
        ),
        (
            "What size jackets did the team order?",
            "The team ordered large jackets.",
            "The team ordered jackets for a small child.",
        ),
        (
            "How often is mail collected?",
            "Mail is collected twice a day.",
            "Mail was collected on Tuesday.",
        ),
        (
            "When does the policy expire?",
            "The policy expires in May.",
            "The policy may expire before noon.",
        ),
        (
            "Does the buyer pay the seller?",
            "The buyer pays the seller directly.",
            "The seller pays the buyer directly.",
        ),
    ] {
        for text in [positive, distractor] {
            run(json!({"op":"rag.index","handle":handle,"id":"doc","text":text}));
            let result = run(
                json!({"op":"rag.answer","handle":handle,"answerMode":"strict","question":question}),
            );
            if text == positive {
                assert_eq!(result["answer"], format!("[1] {positive}"), "{question}");
            } else {
                assert_eq!(result["status"], "no_match", "{question} {text}");
                assert_eq!(result["answer"], Value::Null);
                assert_eq!(result["sources"], json!([]));
            }
        }
    }
}

#[test]
fn fullwidth_and_invisibly_spaced_mask_markers_block_the_quote() {
    let (store, handle) = fixture();
    let run = |req: Value| dispatch_with(Some(&store), &req, "", None).unwrap();
    for mask in [
        "［ＲＥＤＡＣＴＥＤ］",
        "[ M A S K E D ]",
        "[red\u{200b}acted]",
        "*****",
        "████",
        "XXXXX",
    ] {
        let text = format!("The operator code is {mask}123.");
        run(json!({"op":"rag.index","handle":handle,"id":"doc","text":text}));
        let reply = run(
            json!({"op":"rag.answer","handle":handle,"answerMode":"strict","question":"What is the operator code?"}),
        );
        assert_eq!(reply["grounding"]["reason"], "masked", "{mask}");
        assert_eq!(reply["sources"], json!([]));
    }
}

#[test]
fn preserving_subjects_and_relations_across_word_order_changes() {
    let (store, handle) = fixture();
    let run = |req: Value| dispatch_with(Some(&store), &req, "", None).unwrap();
    for (question, statement, distractor) in [
        (
            "How many radios can be stored in cases?",
            "Four radios can be stored in cases.",
            "Radios can be stored in four cases.",
        ),
        (
            "How many times can I extend the booking?",
            "You can extend the booking twice.",
            "You can extend the booking for two days.",
        ),
        (
            "How many times can I renew a loan?",
            "The guide says that you can renew a loan twice.",
            "Renew a loan that expired twice.",
        ),
        (
            "How long after approval does it take to issue the licence?",
            "The licence is issued within five working days of approval.",
            "The licence is issued after approval.",
        ),
        (
            "What size hats did the team order?",
            "The team ordered medium hats.",
            "The team ordered 22 hats.",
        ),
        (
            "What colour tile did the hotel choose?",
            "The hotel chose a blue tile.",
            "The blue hotel chose a tile.",
        ),
        (
            "Who approves the design?",
            "The editor approves the design.",
            "The design requires approval.",
        ),
        (
            "Does the landlord pay insurance?",
            "The landlord pays insurance annually.",
            "The landlord requires the tenant to pay insurance.",
        ),
        (
            "What is the permit fee?",
            "The permit fee is £30.",
            "The permit fee includes a deposit of £30.",
        ),
        (
            "What is the ferry fare?",
            "The ferry fare is $11.",
            "The ferry fare policy is free to download.",
        ),
        (
            "What triggers a shutdown of the engine?",
            "The engine shuts down when the tank is empty.",
            "The engine shuts down on Tuesday.",
        ),
        (
            "How much notice is required to cancel the booking?",
            "The notice period for cancelling the booking is two weeks.",
            "Notice of the booking cancellation is required.",
        ),
        (
            "Where is the visitor meeting point?",
            "The visitor meeting point is the main entrance.",
            "The visitor meeting point is the subject of an enquiry.",
        ),
        (
            "How much is admission for one visitor?",
            "Admission costs £8 per visitor.",
            "Admission costs £8 per group of visitors.",
        ),
        (
            "Who approved the extension?",
            "The extension was approved by the coordinator.",
            "The extension was approved by email.",
        ),
        (
            "When is the equipment due back?",
            "The equipment must be returned by Friday.",
            "We returned the equipment on Friday.",
        ),
        (
            "What is the booking reference?",
            "The booking reference is 427142.",
            "The booking reference is six digits long.",
        ),
        (
            "What is the customer number?",
            "The customer number is 41840122.",
            "The customer number is 8 characters long.",
        ),
        (
            "What is the hall price?",
            "The hall price is £80.",
            "The hall price is £80 below the deposit.",
        ),
        (
            "How long after delivery does it take to book the inspection?",
            "The inspection is booked within five working days of delivery.",
            "The inspection is booked within five working days before delivery.",
        ),
        (
            "What does a locker cost at the station?",
            "The station charges £2 for a locker.",
            "The station offers a locker for the evening.",
        ),
    ] {
        for text in [statement, distractor] {
            run(json!({"op":"rag.index","handle":handle,"id":"doc","text":text}));
            let reply = run(
                json!({"op":"rag.answer","handle":handle,"answerMode":"strict","question":question}),
            );
            if text == statement {
                assert_eq!(reply["answer"], format!("[1] {statement}"), "{question}");
            } else {
                assert_eq!(reply["status"], "no_match", "{question} {text}");
                assert_eq!(reply["sources"], json!([]));
            }
        }
    }
}

#[test]
fn ocr_variants_require_context_and_never_reconstruct_a_value() {
    let (store, handle) = fixture();
    let run = |req: Value| dispatch_with(Some(&store), &req, "", None).unwrap();
    let check = |question: &str, text: &str, supported: bool| {
        run(json!({"op":"rag.index","handle":handle,"id":"scan","text":text}));
        let result = run(
            json!({"op":"rag.answer","handle":handle,"question":question,"answerMode":"strict"}),
        );
        if supported {
            assert_eq!(result["answer"], format!("[1] {text}"), "{question}");
        } else {
            assert_eq!(result["status"], "no_match", "{question} {text}");
        }
    };
    let query = "When does the regional gallery open?";
    let source = "The regional gallery opens at noon.";
    for damaged in ["gallerv", "gallcry", "gattery", "gal lery"] {
        let supported = damaged != "gattery";
        check(&query.replace("gallery", damaged), source, supported);
        check(query, &source.replace("gallery", damaged), supported);
    }
    check(
        "When does the gallery open?",
        "The gallerv opens at noon.",
        false,
    );
    check(query, "The regional gallery opens at 09:3O.", false);
    check(query, "The regional gallery opens in ApriI.", false);
    check(
        "Who checks the equipment?",
        "The morning attendant checks the equipment.",
        true,
    );
    check(
        "Who checks the equipment?",
        "The equipment is checked by morning.",
        false,
    );
    check(
        "À quelle heure ouvre la galerie ?",
        "La galerie ouvre à dix-sept heures.",
        true,
    );
    check(
        "Wo ist das Fahrrad?",
        "Das Fahrrad ist hinter der Garage.",
        true,
    );
    check(
        "¿Qué tipo de cajas usan los mensajeros?",
        "Los mensajeros usan cajas pequeñas.",
        true,
    );
}

#[test]
fn conversational_questions_keep_the_relationship_and_qualifiers() {
    let (store, handle) = fixture();
    let run = |req: Value| dispatch_with(Some(&store), &req, "", None).unwrap();
    for (question, positive, distractor) in [
        (
            "Could you tell me how much the monthly phone allowance is?",
            "The monthly phone allowance is $45.",
            "The monthly phone allowance is reviewed in 2027.",
        ),
        (
            "How long can I borrow a projector?",
            "The loan period for projectors is three days.",
            "Projector loan applications are processed within three days.",
        ),
        (
            "How long can I borrow a laptop?",
            "The laptop loan period is one week.",
            "The laptop loan period was extended by one week.",
        ),
        (
            "How long can I borrow a camera?",
            "The camera loan period is up to ten days.",
            "The camera loan period is reviewed every two years.",
        ),
        (
            "Who should I notify if I lose my keys?",
            "Report lost keys to the building supervisor.",
            "Report lost keys to avoid a fine.",
        ),
        (
            "Who should I notify if I lose my pass?",
            "Report a lost pass to the front desk immediately.",
            "The front desk must report a lost pass to the manager immediately.",
        ),
        (
            "Where should we assemble if the cafeteria is evacuated?",
            "The cafeteria evacuation point is the east lawn.",
            "The cafeteria evacuation point is under review.",
        ),
        (
            "When will I be billed for equipment hire?",
            "Equipment hire is billed on Monday.",
            "Equipment hire is collected on Monday.",
        ),
        (
            "When will I be billed for parking?",
            "Billing for parking is processed every Monday.",
            "The parking billing department is open on Monday.",
        ),
        (
            "By when must I return the laptop?",
            "You must return the laptop by Sunday.",
            "You must return the laptop after the office closes on Sunday.",
        ),
        (
            "How much can I spend on parking per day?",
            "The daily parking allowance is £20.",
            "The monthly parking allowance is £20.",
        ),
        (
            "How much will I pay if I miss the safety briefing?",
            "The missed safety briefing fee is £15.",
            "The missed safety inspection fee is £15.",
        ),
        (
            "What payment methods does the cinema accept?",
            "The cinema accepts cash payments.",
            "The cinema prints accepted payment methods on your card.",
        ),
        (
            "What temperature does the compressor reach?",
            "The compressor reaches 55°C.",
            "The compressor reaches full speed in 55 seconds.",
        ),
        (
            "By when must we return the vans?",
            "We must return the vans by Sunday.",
            "We returned the vans on Sunday.",
        ),
        (
            "On Fridays how early can I catch a train heading north from East Bay?",
            "The first northbound train from East Bay on Friday is at 06:20.",
            "The first northbound train from East Point to East Bay on Friday is at 06:20.",
        ),
        (
            "How late can I catch a boat going south from Beacon?",
            "The last southbound sailing from Beacon Pier is at 20:10.",
            "The last northbound sailing from Beacon Pier is at 20:10.",
        ),
        (
            "What time do I need to put the recycling out by?",
            "Recycling must be out by 06:30.",
            "Recycling must be sorted out by 06:30.",
        ),
    ] {
        let ask = |text: &str| {
            run(
                json!({"op":"rag.index","handle":handle,"id":"source","text":text,"metadata":{"page":5}}),
            );
            run(
                json!({"op":"rag.answer","handle":handle,"question":question,"answerMode":"strict","limit":1}),
            )
        };
        let result = ask(positive);
        assert_eq!(result["answer"], format!("[1] {positive}"), "{question}");
        assert_eq!(result["sources"][0]["metadata"]["page"], 5);
        for text in [
            distractor.to_owned(),
            format!("{} [WITHHELD].", positive.trim_end_matches('.')),
        ] {
            let result = ask(&text);
            assert!(result["answer"].is_null(), "{question} / {text}");
            assert_eq!(result["sources"], json!([]));
        }
    }
}

#[test]
fn conversational_queries_abstain_on_conflicting_values_below_the_limit() {
    let (store, handle) = fixture();
    let run = |req: Value| dispatch_with(Some(&store), &req, "", None).unwrap();
    for (question, text) in [
        (
            "How much can I spend on parking per day?",
            "The daily parking allowance is $9. The parking allowance is $12 per day.",
        ),
        (
            "How long can I borrow a tablet?",
            "The tablet loan period is 4 days. The tablet loan period is 5 days.",
        ),
        (
            "Who should I tell if I lose my permit?",
            "Report a lost permit to the manager. Report a lost permit to the officer.",
        ),
    ] {
        run(json!({"op":"rag.index","handle":handle,"id":"notice","text":text}));
        let result = run(
            json!({"op":"rag.answer","handle":handle,"question":question,"answerMode":"strict","limit":1}),
        );
        assert_eq!(result["status"], "no_match", "{question}");
        assert_eq!(result["sources"], json!([]));
    }
}

#[test]
fn paraphrases_require_the_value_to_describe_the_requested_action() {
    let (store, handle) = fixture();
    let run = |req: Value| dispatch_with(Some(&store), &req, "", None).unwrap();
    for (question, positive, negatives) in [
        (
            "What payment methods does the cinema accept?",
            "The cinema accepts credit card payments.",
            [
                "The cinema accepts complaints about card payments.",
                "The cinema accepts cash payment receipts.",
                "The cinema used to accept cash payments.",
                "The cafe accepts cash payments near the cinema.",
            ],
        ),
        (
            "What temperature does the compressor reach?",
            "The compressor reaches a peak temperature of 65°C.",
            [
                "The compressor reaches full speed at 55°C.",
                "The compressor reaches 75% efficiency when the air is 12°C.",
                "The compressor reaches full power after the motor reaches 100°C.",
                "The compressor may reach 10°C.",
            ],
        ),
        (
            "Who should I tell if I lose my keys?",
            "Report lost keys to the manager in writing.",
            [
                "Report lost keys to the security portal.",
                "Report lost keys to the office mailbox.",
                "Managers report lost keys to the building supervisor.",
                "The report on lost keys to the manager was delayed.",
            ],
        ),
        (
            "How early can I catch a train from East Bay?",
            "The first train from East Bay leaves at 05:30.",
            [
                "The first train from East Bay West is at 05:30.",
                "The first train from East Bay arrives at 05:30.",
                "The first train from East Bay was cancelled at 05:30.",
                "The last train from East Bay arrives at the first stop at 05:30.",
            ],
        ),
    ] {
        for text in std::iter::once(positive).chain(negatives) {
            run(json!({"op":"rag.index","handle":handle,"id":"source","text":text}));
            let result = run(
                json!({"op":"rag.answer","handle":handle,"question":question,"answerMode":"strict","limit":1}),
            );
            if text == positive {
                assert_eq!(result["answer"], format!("[1] {positive}"), "{question}");
            } else {
                assert_eq!(result["status"], "no_match", "{question} / {text}");
                assert_eq!(result["sources"], json!([]));
            }
        }
    }
}

#[test]
fn frequency_questions_require_recurring_evidence_in_the_same_clause() {
    for (text, supported) in [
        ("The courier arrives (daily).", true),
        ("The courier arrives (every Friday).", true),
        ("The courier arrives (twice a day).", true),
        ("The courier arrives (not daily).", false),
        ("The courier arrives (unconfirmed weekly).", false),
        ("The courier arrives (never twice a day).", false),
        ("The courier arrives every Friday.", true),
        ("The courier arrives in two hours.", false),
        ("The courier arrives at noon.", false),
        ("The courier arrives on Tuesday.", false),
        (
            "The courier arrives at noon (mail is collected weekly).",
            false,
        ),
        ("The courier arrives (weekly mail is collected).", false),
        (
            "The courier arrives (every Friday mail is collected).",
            false,
        ),
        (
            "The courier arrives (twice a day mail is collected).",
            false,
        ),
        (
            "The courier arrives at noon (mail (is collected weekly)).",
            false,
        ),
        (
            "The courier arrives weekly (mail is collected daily).",
            true,
        ),
        ("The courier arrives at noon (every two weeks).", true),
        (
            "The courier arrives at noon and mail is collected weekly.",
            false,
        ),
    ] {
        let (store, handle) = fixture();
        let call = |mut req: Value| {
            req["handle"] = handle.clone();
            dispatch_with(Some(&store), &req, "", None).unwrap()
        };
        call(json!({"op":"rag.index","id":"route","text":text}));
        for question in [
            "How often does the courier arrive?",
            "How frequently does the courier arrive?",
        ] {
            let result = call(json!({"op":"rag.answer","answerMode":"strict","question":question}));
            if supported {
                assert_eq!(result["sources"][0]["text"], text, "{question}");
            } else {
                assert_eq!(result["status"], "no_match", "{question} {text}");
                assert_eq!(result["sources"], json!([]));
            }
        }
    }
}

#[test]
fn frequency_questions_respect_members_only_schedules() {
    let (store, handle) = fixture();
    let call = |mut req: Value| {
        req["handle"] = handle.clone();
        dispatch_with(Some(&store), &req, "", None).unwrap()
    };
    for text in [
        "The courier arrives every Friday for members only.",
        "The courier arrives daily only for members.",
        "The courier arrives (daily for members only).",
        "The courier arrives (every Friday for members only).",
        "The courier arrives (daily only for members).",
    ] {
        call(json!({"op":"rag.index","id":"route","text":text}));
        for prefix in ["How often", "How frequently"] {
            let ask = |suffix: &str| {
                let question = format!("{prefix} does the courier arrive{suffix}?");
                call(json!({"op":"rag.answer","answerMode":"strict","question":question}))
            };
            let general = ask("");
            assert_eq!(general["status"], "no_match", "{prefix}");
            assert_eq!(general["sources"], json!([]));
            let qualified = ask(" for members");
            assert_eq!(qualified["sources"][0]["text"], text, "{prefix}");
        }
    }
}

#[test]
fn frequency_questions_match_parenthesized_membership_groups() {
    let (store, handle) = fixture();
    let call = |mut req: Value| {
        req["handle"] = handle.clone();
        dispatch_with(Some(&store), &req, "", None).unwrap()
    };
    for text in [
        "The courier arrives daily for members (gold) only.",
        "The courier arrives (daily only for members (gold)).",
    ] {
        call(json!({"op":"rag.index","id":"route","text":text}));
        for prefix in ["How often", "How frequently"] {
            for group in [
                " for members (gold)",
                " for members gold",
                "",
                " for members (silver)",
                " for members",
            ] {
                let question = format!("{prefix} does the courier arrive{group}?");
                let result =
                    call(json!({"op":"rag.answer","answerMode":"strict","question":question}));
                if group.contains("gold") {
                    assert_eq!(result["sources"][0]["text"], text, "{question} {text}");
                } else {
                    assert_eq!(result["status"], "no_match", "{question} {text}");
                    assert_eq!(result["sources"], json!([]), "{question} {text}");
                }
            }
        }
    }
}
