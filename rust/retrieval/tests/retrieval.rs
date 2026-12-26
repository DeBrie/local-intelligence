use local_intelligence_retrieval::{
    dispatch, Entry, IndexConfig, Rag, RetrievalOptions, VectorStore,
};
use serde_json::{json, Value};

fn entry(id: &str, x: f32, y: f32) -> Entry {
    Entry {
        id: id.into(),
        embedding: vec![x, y],
        metadata: json!({"page":2}),
        text: "page text".into(),
    }
}

#[test]
fn vectors_reopen_replace_rollback_and_check_identity() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store.sqlite");
    let config = IndexConfig::new("alpha", 2);
    let mut store = VectorStore::open(&path, config.clone()).unwrap();
    assert_eq!(
        store
            .upsert(
                &[entry("a", 2., 0.), entry("b", 3., 4.), entry("a", 0., 1.)],
                true
            )
            .unwrap(),
        2
    );
    assert!(store
        .upsert(&[entry("a", 0., 1.), entry("c", 0., 0.)], false)
        .is_err());
    assert!(store.upsert(&[entry("a", f32::NAN, 1.)], false).is_err());
    drop(store);
    let mut store = VectorStore::open(&path, config.clone()).unwrap();
    assert_eq!(store.stats().unwrap().total_entries, 2);
    assert_eq!(store.get("a").unwrap().unwrap().embedding, vec![2., 0.]);
    let found = store.search(&[1., 0.], Default::default()).unwrap();
    assert_eq!(found[0].id, "a");
    assert!((found[1].similarity - 0.6).abs() < 1e-5);
    assert_eq!(found[1].metadata, json!({"page":2}));
    store.upsert(&[entry("a", 0., 1.)], false).unwrap();
    assert_eq!(
        store.search(&[1., 0.], Default::default()).unwrap()[0].id,
        "b"
    );
    assert!(store.remove("a").unwrap());
    assert!(!store.remove("a").unwrap());
    store.clear().unwrap();
    assert_eq!(store.stats().unwrap().total_entries, 0);
    drop(store);
    assert!(VectorStore::open(&path, IndexConfig::new("beta", 2)).is_err());
    assert!(VectorStore::open(&path, IndexConfig::new("alpha", 3)).is_err());
    let mut changed = config.clone();
    changed.revision = "v2".into();
    assert!(VectorStore::open(&path, changed).is_err());
    let mut changed = config.clone();
    changed.preprocessing = "another".into();
    assert!(VectorStore::open(&path, changed).is_err());
    let mut changed = config;
    changed.table_name = "index;bad".into();
    assert!(VectorStore::open(&path, changed).is_err());
}

#[test]
fn legacy_l2_search_uses_cosine_without_rewriting_vectors() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("legacy.sqlite");
    // Open one store to register the extension on this SQLite library.
    let _registration = VectorStore::open(":memory:", IndexConfig::new("legacy", 2)).unwrap();
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch("CREATE TABLE vector_index(rowid INTEGER PRIMARY KEY,doc_id TEXT UNIQUE,text TEXT,embedding TEXT,metadata TEXT,created_at INTEGER);
    INSERT INTO vector_index VALUES(1,'far','far','[20,0]',NULL,100),(2,'near','near','[1,1]',NULL,101);
    CREATE VIRTUAL TABLE vector_index_vec USING vec0(embedding float[2]);
    INSERT INTO vector_index_vec(rowid,embedding) SELECT rowid,embedding FROM vector_index;").unwrap();
    let store = VectorStore::open(&path, IndexConfig::new("legacy", 2)).unwrap();
    assert_eq!(
        store.search(&[1., 0.], Default::default()).unwrap()[0].id,
        "far"
    );
    assert_eq!(
        db.query_row(
            "SELECT embedding FROM vector_index WHERE rowid=1",
            [],
            |row| row.get::<_, String>(0)
        )
        .unwrap(),
        "[20,0]"
    );
}

#[test]
fn rag_reopens_and_replaces_chunks_with_metadata_and_context_limits() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("manual.sqlite");
    let mut rag = Rag::open(&path, "manual").unwrap();
    assert_eq!(
        rag.index("p1", "🌳 charge for six hours", json!({"page":1}), 10)
            .unwrap(),
        3
    );
    drop(rag);
    let mut rag = Rag::open(&path, "manual").unwrap();
    let options = RetrievalOptions {
        max_context_chars: 3,
        ..Default::default()
    };
    let hits = rag.retrieve("how do I charge?", options).unwrap();
    assert_eq!(hits[0].text, "🌳 c");
    assert_eq!(hits[0].metadata, json!({"page":1}));
    let answer = rag
        .answer_with("charge", Default::default(), |question, sources| {
            Ok(format!("{question}: {}", sources[0].text))
        })
        .unwrap();
    assert_eq!(answer.answer.as_deref(), Some("charge: 🌳 charge"));
    rag.index("p1", "Restart device", Value::Null, 80).unwrap();
    let answer = rag
        .answer_with("charge", Default::default(), |_, _| {
            panic!("generator should not be called")
        })
        .unwrap();
    assert_eq!(answer.status, "no_match");
    assert!(answer.answer.is_none());
    assert!(rag.remove("p1").unwrap());
    assert!(rag
        .retrieve("restart", Default::default())
        .unwrap()
        .is_empty());
}

#[test]
fn json_stateless_bridge() {
    let dir = tempfile::tempdir().unwrap();
    let call = |mut request: Value| {
        request["databasePath"] = json!(dir.path().join("local.db"));
        request["modelId"] = json!("demo");
        request["embeddingDimensions"] = json!(2);
        serde_json::from_str::<Value>(&dispatch(&request.to_string()).unwrap()).unwrap()
    };
    call(json!({"op":"vector.upsert","entries":[{"id":"a","embedding":[2,1]}]}));
    assert_eq!(
        call(json!({"op":"vector.search","embedding":[2,1]}))[0]["id"],
        "a"
    );
    call(json!({"op":"rag.index","id":"page","text":"Press reset."}));
    let answer = call(json!({"op":"rag.answer","question":"Where is reset?"}));
    assert_eq!(answer["answer"], "[1] Press reset.");
    assert_eq!(answer["sources"][0]["id"], "page");
}

#[test]
fn mobile_sessions_resolve_paths_and_close_handles() {
    use local_intelligence_retrieval::Retrieval;
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().to_str().unwrap();
    let module = Retrieval::default();
    let call = |request: Value| {
        let response = module.dispatch_in(&request.to_string(), dir).unwrap();
        serde_json::from_str::<Value>(&response).unwrap()
    };
    let id = call(json!({"op":"rag.open","databasePath":"manual.sqlite"}));
    assert!(root.path().join("manual.sqlite").is_file());
    call(json!({"op":"rag.index","handle":id,"id":"doc","text":"Press reset."}));
    let read = json!({"op":"rag.answer","handle":id,"question":"reset"});
    assert_eq!(call(read.clone())["answer"], "[1] Press reset.");
    assert!(Retrieval::default()
        .dispatch_in(&read.to_string(), dir)
        .is_err());
    call(json!({"op":"close","handle":id}));
    assert!(module.dispatch_in(&read.to_string(), dir).is_err());
    let other = tempfile::tempdir().unwrap();
    let full = root.path().join("manual.sqlite");
    let request = json!({"op":"rag.answer","databasePath":full,"question":"reset"});
    let response = module
        .dispatch_in(&request.to_string(), other.path().to_str().unwrap())
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&response).unwrap()["answer"],
        "[1] Press reset."
    );
}

#[test]
fn memory_handles_are_private_and_never_create_files() {
    use local_intelligence_retrieval::Retrieval;
    let root = tempfile::tempdir().unwrap();
    let module = Retrieval::default();
    let call = |request: Value| {
        let response = module
            .dispatch_in(&request.to_string(), root.path().to_str().unwrap())
            .unwrap();
        serde_json::from_str::<Value>(&response).unwrap()
    };
    let open = json!({"op":"vector.open","databasePath":":memory:","modelId":"test","embeddingDimensions":2});
    assert!(dispatch(&open.to_string()).is_err());
    let first = call(open.clone());
    let second = call(open);
    call(json!({"op":"vector.upsert","handle":first,"entries":[{"id":"a","embedding":[2,1]}]}));
    assert_eq!(
        call(json!({"op":"vector.stats","handle":first}))["totalEntries"],
        1
    );
    assert_eq!(
        call(json!({"op":"vector.stats","handle":second}))["totalEntries"],
        0
    );
    assert_eq!(root.path().read_dir().unwrap().count(), 0);
}
