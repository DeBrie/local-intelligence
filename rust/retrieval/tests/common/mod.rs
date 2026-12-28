use local_intelligence_retrieval::{dispatch_with, Retrieval};
use serde_json::{json, Value};

pub fn answer(question: &str, text: &str) -> Value {
    let store = Retrieval::default();
    let run = |req: Value| dispatch_with(Some(&store), &req, "", None).unwrap();
    let handle = run(json!({"op":"rag.open","databasePath":":memory:"}));
    run(json!({"op":"rag.index","handle":handle,"id":"notice","text":text}));
    run(
        json!({"op":"rag.answer","handle":handle,"question":question,"answerMode":"strict","limit":1}),
    )
}
