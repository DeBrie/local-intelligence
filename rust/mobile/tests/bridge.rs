use local_intelligence_mobile::{BertSession, MobileError, MobileRetrieval, MobileTokenizer};
use std::path::Path;

#[test]
fn utf16_offsets_and_truncation_survive_the_bridge() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../tokenizer/fixtures/vocab.txt"
    );
    let tokenizer = MobileTokenizer::load(path.into()).unwrap();
    let result = tokenizer.encode("🌱 hello world".into(), 4, true).unwrap();
    assert!(result.truncated);
    assert_eq!(result.token_count, 4);
    assert_eq!(result.token_to_char_start, [-1, 0, 3, -1]);
    assert_eq!(result.token_to_char_end, [-1, 2, 8, -1]);
}

#[test]
fn retrieval_handles_are_scoped_to_one_module() {
    let first = MobileRetrieval::new();
    let second = MobileRetrieval::new();
    let handle = first
        .execute_retrieval(
            r#"{"op":"rag.open","databasePath":":memory:"}"#.into(),
            String::new(),
        )
        .unwrap();
    let request =
        format!(r#"{{"op":"rag.index","id":"doc","text":"Local data","handle":{handle}}}"#);
    assert!(matches!(
        second.execute_retrieval(request.clone(), String::new()),
        Err(MobileError::Failure { .. })
    ));
    assert_eq!(
        first
            .execute_retrieval(request.clone(), String::new())
            .unwrap(),
        r#"{"chunks":1}"#
    );
    first
        .execute_retrieval(
            format!(r#"{{"op":"close","handle":{handle}}}"#),
            String::new(),
        )
        .unwrap();
    assert!(first.execute_retrieval(request, String::new()).is_err());
}

#[test]
fn invalid_thread_counts_fail_before_accessing_model_assets() {
    for count in [0, 257, u32::MAX] {
        assert!(matches!(
            BertSession::load_with_threads(String::new(), String::new(), Some(count)),
            Err(MobileError::Failure { detail }) if detail.contains("intraOpNumThreads")
        ));
    }
}

#[test]
#[ignore = "requires local benchmark models and ONNX Runtime"]
fn bert_sessions_use_mobile_filenames_and_reject_partial_scans() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/benchmarks");
    let load = |id: &str, threads| {
        let directory = root.join(id).join("latest");
        let cache = tempfile::tempdir_in(&root).unwrap();
        let graph = cache.path().join(format!("{id}.onnx"));
        let vocab = cache.path().join(format!("{id}.vocab.txt"));
        std::fs::copy(directory.join("model.onnx"), &graph).unwrap();
        std::fs::copy(directory.join("vocab.txt"), &vocab).unwrap();
        std::fs::hard_link(
            directory.join("model.onnx.data"),
            cache.path().join("model.onnx.data"),
        )
        .unwrap();
        let graph = graph.to_string_lossy().into_owned();
        let vocab = vocab.to_string_lossy().into_owned();
        let session = match threads {
            None => BertSession::load(graph, vocab),
            Some(_) => BertSession::load_with_threads(graph, vocab, threads),
        }
        .unwrap();
        assert_eq!(session.intra_op_num_threads(), threads);
        (session, cache)
    };
    let (pii, _pii_files) = load("bert-small-pii", None);
    assert!(matches!(
        pii.detect("hello ".repeat(511), 0.5),
        Err(MobileError::TooLong)
    ));
    assert!(pii
        .detect("🌱 My name is John Smith.".into(), 0.5)
        .unwrap()
        .iter()
        .any(|span| span.kind == "person" && span.start_index == 14));
    let (sentiment, _sst_files) = load("distilbert-sst2", Some(1));
    let scores = sentiment
        .sentiment("I love this film!".into(), 0.5)
        .unwrap();
    assert_eq!(scores.label, "positive");
    assert!(scores.positive > 0.9 && scores.negative < 0.1);
}
