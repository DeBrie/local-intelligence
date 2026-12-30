use local_intelligence_retrieval::{dispatch_with, Hybrid, Retrieval};
use serde_json::{json, Value};
#[test]
fn document_scope_is_validated_before_ranking() {
    let store = Retrieval::default();
    let run = |req: Value| dispatch_with(Some(&store), &req, "", None);
    let handle = run(json!({"op":"rag.open","databasePath":":memory:"})).unwrap();
    for (id, text) in [
        ("old", "Atlas owner"),
        ("new's", "The Atlas project owner is Maya Chen."),
    ] {
        run(json!({"op":"rag.index","handle":handle,"id":id,"text":text})).unwrap();
    }
    let mut req = json!({"handle":handle,"op":"rag.retrieve","question":"Atlas owner","limit":1});
    assert_eq!(run(req.clone()).unwrap()[0]["id"], "old");
    for bad in [
        json!(null),
        json!("old"),
        json!([null]),
        json!([" "]),
        json!([123]),
    ] {
        req["documentIds"] = bad;
        assert!(run(req.clone()).is_err());
    }
    for ids in [json!([]), json!(["missing"]), json!(["OLD"])] {
        req["documentIds"] = ids;
        assert_eq!(run(req.clone()).unwrap(), json!([]));
    }
    req["documentIds"] = json!(["new's", "new's"]);
    assert_eq!(run(req.clone()).unwrap()[0]["id"], "new's");
    req["op"] = json!("rag.answer");
    req["answerMode"] = json!("strict");
    req["question"] = json!("Who is the Atlas project owner?");
    assert_eq!(run(req.clone()).unwrap()["sources"][0]["id"], "new's");
    req["documentIds"] = json!([]);
    assert_eq!(run(req).unwrap()["sources"], json!([]));
}
#[test]
fn hybrid_applies_scope_to_both_candidate_pools() {
    let store = Retrieval::default();
    let handle = dispatch_with(
        Some(&store),
        &json!({"op":"rag.open","databasePath":":memory:"}),
        "",
        None,
    )
    .unwrap();
    let mut engine = Hybrid {
        fingerprint: "constant",
        embed: &mut |_| Ok(vec![1., 0.]),
        rerank: false,
    };
    let mut run = |req: Value| dispatch_with(Some(&store), &req, "", Some(&mut engine)).unwrap();
    for n in 0..30 {
        run(json!({"op":"rag.index","handle":handle,"id":n.to_string(),"text":"Atlas owner"}));
    }
    let req = json!({"op":"rag.retrieve","handle":handle,"question":"Atlas owner","documentIds":["29"],"limit":1});
    assert_eq!(run(req)[0]["id"], "29");
}
