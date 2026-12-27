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
