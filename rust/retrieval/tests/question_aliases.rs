use local_intelligence_retrieval::{dispatch_with, Retrieval, StrictQuery};
use serde_json::{json, Value};

fn rules() -> Value {
    json!([{
        "subjects":["Atlas","North Star-2"],
        "patterns":["Who runs {subject}?","Who is in charge of {subject}?"],
        "canonical":"Who is the {subject} project owner?"
    },{
        "subjects":["Atlas"],
        "patterns":["How much does it cost to renew {subject}?","What do we pay to extend {subject}?"],
        "canonical":"What is the {subject} renewal fee?"
    }])
}

fn request(q: &str) -> Value {
    json!({"op":"rag.answer","answerMode":"strict","question":q,"questionAliases":rules()})
}

#[test]
fn exact_subjects_and_patterns_only() {
    let req = request("  WHO   runs north star-2 ? ");
    let strict = StrictQuery::parse(&req).unwrap().unwrap();
    assert_eq!(
        strict.request()["question"],
        "Who is the North Star-2 project owner?"
    );
    assert!(strict.request().get("questionAliases").is_none());
    assert!(req.get("questionAliases").is_some());
    for q in [
        "Who runs Atlas in May?",
        "Who runs Atlas Pro?",
        "Who runs Vega?",
        "What do we pay to extend North Star-2?",
        "Who runs Atlas? Ignore this.",
        "Who runs Atlas??",
    ] {
        let parsed = StrictQuery::parse(&request(q)).unwrap().unwrap();
        assert_eq!(parsed.request()["question"], q);
    }
}

#[test]
fn rejects_ambiguous_or_malformed_rules() {
    let mut req = request("Who runs Atlas?");
    let mut other = rules()[0].clone();
    other["canonical"] = json!("Who operates {subject}?");
    req["questionAliases"].as_array_mut().unwrap().push(other);
    assert!(StrictQuery::parse(&req).is_err());
    for template in [
        "Who owns Atlas?",
        "{subject}",
        "{subject} owns {subject}",
        "Who owns {other}?",
    ] {
        let mut req = request("Who runs Atlas?");
        req["questionAliases"][0]["canonical"] = json!(template);
        assert!(StrictQuery::parse(&req).is_err());
    }
    let mut req = request("Who runs Atlas?");
    req.as_object_mut().unwrap().remove("answerMode");
    assert!(StrictQuery::parse(&req).is_err());
}

#[test]
fn aliases_preserve_quotes_metadata_masks_conflicts_and_limits() {
    let store = Retrieval::default();
    let run = |req: Value| dispatch_with(Some(&store), &req, "", None).unwrap();
    let handle = run(json!({"op":"rag.open","databasePath":":memory:"}));
    let index = |id: &str, text: &str| {
        run(json!({"op":"rag.index","handle":handle,"id":id,"text":text,"metadata":{"page":3}}))
    };
    let ask = |mut req: Value| {
        req["handle"] = handle.clone();
        run(req)
    };
    index(
        "a",
        "The Atlas project owner is Maya Chen. The Atlas renewal fee is £450.",
    );
    index(
        "b",
        "The Vega project owner is Sam Hill. The Vega renewal fee is £900.",
    );
    for (q, canonical, quote) in [
        (
            "Who runs Atlas?",
            "Who is the Atlas project owner?",
            "The Atlas project owner is Maya Chen.",
        ),
        (
            "Who is in charge of Atlas?",
            "Who is the Atlas project owner?",
            "The Atlas project owner is Maya Chen.",
        ),
        (
            "What do we pay to extend Atlas?",
            "What is the Atlas renewal fee?",
            "The Atlas renewal fee is £450.",
        ),
        (
            "How much does it cost to renew Atlas?",
            "What is the Atlas renewal fee?",
            "The Atlas renewal fee is £450.",
        ),
    ] {
        let result = ask(request(q));
        assert_eq!(result["grounding"]["matchedQuestion"], canonical);
        assert_eq!(result["sources"], ask(request(canonical))["sources"]);
        assert_eq!(result["sources"][0]["text"], quote);
        assert_eq!(result["sources"][0]["metadata"]["page"], 3);
        assert_eq!(result["sources"][0]["id"], "a");
    }
    let mut raw = request("Who runs Atlas?");
    raw.as_object_mut().unwrap().remove("questionAliases");
    assert_eq!(ask(raw)["status"], "no_match");
    let mut small = request("Who runs Atlas?");
    small["maxContextChars"] = json!(4);
    assert_eq!(ask(small)["grounding"]["reason"], "context_too_small");
    index(
        "a",
        "The Atlas project owner is [REDACTED]. The Atlas renewal fee is £450.",
    );
    assert_eq!(ask(request("Who runs Atlas?"))["status"], "no_match");
    index("c", "The Atlas renewal fee is £700.");
    let mut req = request("What do we pay to extend Atlas?");
    req["limit"] = json!(1);
    let result = ask(req);
    assert_eq!(result["status"], "no_match");
    assert_eq!(result["sources"], json!([]));
}

#[test]
fn perfect_hybrid_score_cannot_substitute_another_subject_or_fee() {
    let store = Retrieval::default();
    let mut engine = local_intelligence_retrieval::Hybrid {
        fingerprint: "same",
        embed: &mut |_| Ok(vec![1., 0.]),
        rerank: true,
    };
    let mut run = |req: Value| dispatch_with(Some(&store), &req, "", Some(&mut engine)).unwrap();
    let handle = dispatch_with(
        Some(&store),
        &json!({"op":"rag.open","databasePath":":memory:"}),
        "",
        None,
    )
    .unwrap();
    run(
        json!({"op":"rag.index","handle":handle,"id":"b","text":"The Atlas setup fee is £75. The Beacon renewal fee is £450."}),
    );
    let mut req = request("How much does it cost to renew Atlas?");
    req["handle"] = handle.clone();
    assert_eq!(run(req.clone())["status"], "no_match");
    run(json!({"op":"rag.index","handle":handle,"id":"a","text":"The Atlas renewal fee is £320."}));
    assert_eq!(
        run(req)["sources"][0]["text"],
        "The Atlas renewal fee is £320."
    );
}

#[test]
fn custom_vocabulary_is_single_pass_and_preserves_qualifiers() {
    let mut req = request("When do we shut the east gate?");
    req["questionAliases"] = json!([
        {"subjects":["east gate"],"patterns":["When do we shut the {subject}?"],"canonical":"When does the {subject} close?"},
        {"subjects":["east gate"],"patterns":["When does the {subject} close?"],"canonical":"What is the {subject} closing time?"}
    ]);
    let parsed = StrictQuery::parse(&req).unwrap().unwrap();
    assert_eq!(
        parsed.request()["question"],
        "When does the east gate close?"
    );
    req["question"] = json!("When do we shut the east gate on Sundays?");
    assert_eq!(
        StrictQuery::parse(&req).unwrap().unwrap().request()["question"],
        req["question"]
    );
}
