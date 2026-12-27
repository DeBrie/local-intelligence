use local_intelligence_retrieval::{dispatch, dispatch_with, Error, Hybrid, Rag, Retrieval};
use serde_json::{json, Value};

#[test]
fn page_replacements_are_atomic_and_preserve_original_page_numbers() {
    let mut rag = Rag::open(":memory:", "manual").unwrap();
    let pages = ["first page".into(), "  ".into(), "second line".into()];
    assert_eq!(rag.index_pages("ticket", &pages, 80).unwrap(), 2);
    let hits = rag.retrieve("second", Default::default()).unwrap();
    assert_eq!(hits[0].metadata, json!({"page":3}));
    assert_eq!(hits[0].chunk, 1);
    assert!(rag.index_pages("ticket", &[" ".into()], 80).is_err());
    assert_eq!(rag.retrieve("first", Default::default()).unwrap().len(), 1);
    rag.index_pages("ticket", &["replacement".into()], 80)
        .unwrap();
    assert!(rag
        .retrieve("second", Default::default())
        .unwrap()
        .is_empty());
}

#[test]
fn bm25_and_dense_candidates_fuse_then_rerank_and_filter() {
    let engine = &mut Hybrid {
        fingerprint: "test",
        embed: &mut |text| {
            Ok(match text {
                "ticket" => vec![0.5, 0.866],
                "lost" => vec![0., -1.],
                _ => vec![1., 0.],
            })
        },
        rerank: false,
    };
    let module = Retrieval::default();
    let handle = dispatch_with(
        Some(&module),
        &json!({"op":"rag.open","databasePath":":memory:"}),
        "",
        None,
    )
    .unwrap();
    let call = |mut request: Value, model: &mut Hybrid<'_>| {
        request["handle"] = handle.clone();
        dispatch_with(Some(&module), &request, "", Some(model)).unwrap()
    };
    call(json!({"op":"rag.index","id":"a","text":"ticket"}), engine);
    call(
        json!({"op":"rag.index","id":"b","text":"Admission prices","metadata":{"page":2}}),
        engine,
    );
    // The lower-cosine hit is on both lists. An exact tie-break by BM25
    // would miss the semantically stronger hit that has no shared terms.
    let query = json!({"op":"rag.retrieve","question":"ticket fares"});
    assert_eq!(call(query.clone(), engine)[0]["id"], "a");
    engine.rerank = true;
    let hits = call(query.clone(), engine);
    assert_eq!(hits[0]["id"], "b");
    assert_eq!(hits[0]["metadata"]["page"], 2);
    assert_eq!(hits[1]["id"], "a");
    // A caller-supplied embedder cannot satisfy a cross-encoder cutoff.
    let mut gated = query.clone();
    gated["handle"] = handle.clone();
    gated["hybrid"] = json!({"minRerankScore":0});
    assert!(matches!(
        dispatch_with(Some(&module), &gated, "", Some(engine)),
        Err(Error::Invalid(
            "Neural reranking requires the SDK language feature"
        ))
    ));
    let clear = json!({"op":"rag.answer","question":"lost"});
    assert_eq!(
        call(clear, engine),
        json!({"status":"no_match","answer":null,"sources":[]})
    );
    for key in ["limit", "maxContextChars"] {
        let mut zero = query.clone();
        zero[key] = json!(0);
        assert_eq!(call(zero, engine), json!([]));
    }
    let short = call(
        json!({"op":"rag.answer","question":"ticket fares","minSimilarity":0.8,"maxContextChars":3}),
        engine,
    );
    assert_eq!(short["answer"], "[1] Adm");
    assert_eq!(short["sources"].as_array().unwrap().len(), 1);
}

#[test]
fn hybrid_reopen_rollback_remove_and_reindex_legacy_text() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("manual.sqlite");
    let mut engine = Hybrid {
        fingerprint: "v1",
        rerank: true,
        embed: &mut |s| match s {
            "invalid" => Err(Error::Embedding("bad input".into())),
            "NaN" => Ok(vec![f32::NAN, 0.]),
            "restart" => Ok(vec![0., 1.]),
            _ => Ok(vec![1., 0.]),
        },
    };
    let mut rag = Rag::open(&path, "manual").unwrap();
    rag.index_pages_with("a", &["alpha".into(), "beta".into()], 80, Some(&mut engine))
        .unwrap();
    rag.index_pages_with("b", &["other".into()], 80, Some(&mut engine))
        .unwrap();
    drop(rag);
    let query =
        json!({"op":"rag.answer","question":"alpha","databasePath":path,"tableName":"manual"});
    let ask = |engine: &mut Hybrid<'_>| dispatch_with(None, &query, "", Some(engine));
    assert_eq!(ask(&mut engine).unwrap()["sources"][0]["id"], "a");
    let mut rag = Rag::open(&path, "manual").unwrap();
    for invalid in ["NaN", "invalid"] {
        assert!(rag
            .index_pages_with("a", &["one".into(), invalid.into()], 80, Some(&mut engine))
            .is_err());
    }
    engine.fingerprint = "v2";
    assert!(ask(&mut engine).is_err());
    // During replacement the old document has already been deleted within the
    // transaction when the different model is detected, so this tests rollback.
    assert!(rag
        .index_pages_with("a", &["restart".into()], 80, Some(&mut engine))
        .is_err());
    engine.fingerprint = "v1";
    assert_eq!(ask(&mut engine).unwrap()["sources"][0]["text"], "alpha");
    rag.index("a", "restart", Value::Null, 80).unwrap();
    assert!(ask(&mut engine).is_err());
    rag.index_pages_with("a", &["restart".into()], 80, Some(&mut engine))
        .unwrap();
    assert_eq!(ask(&mut engine).unwrap()["sources"][0]["id"], "b");
    rag.remove("b").unwrap();
    assert_eq!(ask(&mut engine).unwrap()["status"], "no_match");
    rag.remove("a").unwrap();
    assert_eq!(ask(&mut engine).unwrap()["status"], "no_match");
    let db = rusqlite::Connection::open(path).unwrap();
    for sql in [
        "SELECT count(*) FROM manual_dense",
        "SELECT count(*) FROM manual_fts WHERE manual_fts MATCH 'alpha OR beta OR restart OR other'",
    ] {
        assert_eq!(db.query_row(sql,[],|r|r.get::<_,usize>(0)).unwrap(),0);
    }
}

#[test]
fn storage_only_calls_never_silently_downgrade_hybrid() {
    let err = dispatch(r#"{"op":"rag.answer","hybrid":{"modelPath":"missing"}}"#).unwrap_err();
    assert!(err.to_string().contains("embedding session"));
}

#[test]
fn application_table_names_do_not_collide_with_ranking_aliases() {
    let dir = tempfile::tempdir().unwrap();
    let mut engine = Hybrid {
        fingerprint: "one",
        rerank: true,
        embed: &mut |_| Ok(vec![1., 0.]),
    };
    for table in ["lex", "sem", "ranks", "fused", "query"] {
        let mut rag = Rag::open(dir.path().join("manual.sqlite"), table).unwrap();
        rag.index_pages_with("a", &["hello".into()], 80, Some(&mut engine))
            .unwrap();
        let hits = rag
            .retrieve_hybrid("hello", Default::default(), &mut engine)
            .unwrap();
        assert_eq!(hits[0].id, "a");
        assert_eq!(
            rag.retrieve("hello", Default::default()).unwrap()[0].id,
            "a"
        );
    }
}
