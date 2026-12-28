use local_intelligence_retrieval::{dispatch_with, Hybrid, Retrieval};
use serde_json::{json, Value};
use std::fs;

fn location(name: &str, key: u8) -> Value {
    json!({"encryptedPath": name, "keyHex": format!("{key:02x}").repeat(32)})
}

#[test]
fn encrypted_rag_reopens_and_fails_closed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.li");
    let file = location("notes.li", 15);
    let call = |r: Value| dispatch_with(None, &r, dir.path().to_str().unwrap(), None);
    let text = "Confidential renewal fee is £450.";
    let index = json!({"op":"rag.index","id":"secret-id","databasePath":file,"text":text,"metadata":{"type":"secret-type"}});
    call(index.clone()).unwrap();
    let bytes = fs::read(&path).unwrap();
    for entry in fs::read_dir(dir.path()).unwrap() {
        let data = fs::read(entry.unwrap().path()).unwrap();
        for secret in [
            "Confidential",
            "SQLite format",
            "secret-id",
            "secret-type",
            file["keyHex"].as_str().unwrap(),
        ] {
            assert!(!data.windows(secret.len()).any(|w| w == secret.as_bytes()));
        }
    }
    let ask = json!({"op":"rag.answer","databasePath":file,"answerMode":"strict","question":"What is the renewal fee?"});
    assert_eq!(call(ask.clone()).unwrap()["answer"], format!("[1] {text}"));
    assert_eq!(bytes, fs::read(&path).unwrap());
    for bad in [
        json!("notes.li"),
        location("notes.li", 16),
        json!({"encryptedPath":"notes.li"}),
        json!({"encryptedPath":"notes.li","keyHex":"secret"}),
    ] {
        let mut req = index.clone();
        req["databasePath"] = bad;
        assert!(call(req).is_err());
        assert_eq!(bytes, fs::read(&path).unwrap());
    }
    call(index.clone()).unwrap();
    let mut changed = fs::read(&path).unwrap();
    assert_ne!(bytes, changed);
    changed[42] ^= 0x80;
    fs::write(&path, &changed).unwrap();
    assert!(call(index).is_err());
    assert_eq!(changed, fs::read(&path).unwrap());
    fs::write(&path, bytes).unwrap();
    assert_eq!(
        call(json!({"op":"rag.remove","databasePath":file,"id":"secret-id"})).unwrap(),
        true
    );
    assert_eq!(call(ask).unwrap()["status"], "no_match");
}

#[test]
fn migrate_a_shared_database_and_rotate_keys_without_overwriting() {
    let dir = tempfile::tempdir().unwrap();
    let call = |r: Value| dispatch_with(None, &r, dir.path().to_str().unwrap(), None);
    let file = location("copy.li", 10);
    let rotated = location("rotated.li", 11);
    let mut vector = json!({"op":"vector.upsert","databasePath":"old.db","embeddingDimensions":2,"modelId":"test",
        "entries":[{"id":"test","embedding":[1.0,0.0],"text":"hidden"}]});
    call(vector.clone()).unwrap();
    call(json!({"op":"rag.index","databasePath":"old.db","id":"test","text":"old text"})).unwrap();
    let migrate = json!({"op":"rag.backup","databasePath":"old.db","destination":file});
    call(migrate.clone()).unwrap();
    assert!(call(migrate).is_err());
    assert!(call(json!({"op":"rag.stats","databasePath":location("old.db",10)})).is_err());
    assert_eq!(
        call(json!({"op":"rag.stats","databasePath":"old.db"})).unwrap()["documents"],
        1
    );
    call(json!({"op":"vector.backup","databasePath":file,"destination":rotated})).unwrap();
    assert!(call(json!({"op":"rag.stats","databasePath":location("rotated.li",10)})).is_err());
    vector["databasePath"] = rotated.clone();
    vector["op"] = json!("vector.search");
    vector["embedding"] = json!([1.0, 0.0]);
    assert_eq!(call(vector.clone()).unwrap()[0]["text"], "hidden");
    vector["op"] = json!("vector.clear");
    call(vector.clone()).unwrap();
    vector["op"] = json!("vector.stats");
    assert_eq!(call(vector).unwrap()["totalEntries"], 0);
    assert_eq!(
        call(json!({"op":"rag.stats","databasePath":rotated})).unwrap()["chunks"],
        1
    );
}

#[test]
fn mobile_lock_excludes_other_handles_and_hybrid_clear_removes_every_posting() {
    let dir = tempfile::tempdir().unwrap();
    let module = Retrieval::default();
    let file = location("search.li", 25);
    let mut encoder = Hybrid {
        fingerprint: "mini",
        embed: &mut |_| Ok(vec![1., 0.]),
        rerank: true,
    };
    let mut call = |r: Value| {
        let hybrid = r.get("hybrid").is_some().then_some(&mut encoder);
        dispatch_with(Some(&module), &r, dir.path().to_str().unwrap(), hybrid)
    };
    let open = json!({"op":"rag.open","databasePath":file});
    let handle = call(open.clone()).unwrap();
    assert!(call(open.clone()).is_err());
    call(json!({"op":"rag.index","handle":handle,"id":"abc","text":"Some evidence.","hybrid":{}}))
        .unwrap();
    call(json!({"op":"close","handle":handle})).unwrap();
    let handle = call(open.clone()).unwrap();
    let query = json!({"op":"rag.retrieve","handle":handle,"question":"evidence","hybrid":{}});
    assert_eq!(call(query.clone()).unwrap()[0]["id"], "abc");
    call(json!({"op":"rag.clear","handle":handle})).unwrap();
    assert_eq!(call(query).unwrap(), json!([]));
    call(json!({"op":"close","handle":handle})).unwrap();
    assert_eq!(
        call(json!({"op":"rag.stats","databasePath":file})).unwrap()["documents"],
        0
    );
}

#[test]
fn encrypted_backup_captures_wal_updates_and_rejects_missing_sources() {
    let dir = tempfile::tempdir().unwrap();
    let call = |r: Value| dispatch_with(None, &r, dir.path().to_str().unwrap(), None);
    let dst = location("copy.li", 20);
    let backup = json!({"op":"rag.backup","databasePath":"old.db","destination":dst});
    assert!(call(backup.clone()).is_err());
    let plain = rusqlite::Connection::open(dir.path().join("old.db")).unwrap();
    plain.execute_batch("PRAGMA journal_mode=WAL;").unwrap();
    call(json!({"op":"rag.index","databasePath":"old.db","id":"doc","text":"Read this evidence."}))
        .unwrap();
    call(backup).unwrap();
    assert_eq!(
        call(json!({"op":"rag.stats","databasePath":dst})).unwrap()["documents"],
        1
    );
}
