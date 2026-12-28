//! Change a single claim's scope or polarity while retaining its query terms.
use local_intelligence_retrieval::{dispatch_with, Retrieval};
use serde_json::{json, Value};

#[test]
fn conditional_historical_and_incidental_mentions_are_insufficient() {
    let store = Retrieval::default();
    let handle = dispatch_with(
        Some(&store),
        &json!({"op":"rag.open","databasePath":":memory:"}),
        "",
        None,
    )
    .unwrap();
    let send = |mut request: Value| {
        request["handle"] = handle.clone();
        dispatch_with(Some(&store), &request, "", None).unwrap()
    };
    let check = |question: &str, truth: &str, negatives: &[&str]| {
        for sentence in std::iter::once(truth).chain(negatives.iter().copied()) {
            send(json!({"op":"rag.index","id":"note","text":sentence}));
            let answer = send(json!({"op":"rag.answer","answerMode":"strict","question":question}));
            if sentence == truth {
                assert_eq!(answer["answer"], format!("[1] {truth}"), "{question}");
            } else {
                assert_eq!(answer["status"], "no_match", "{question} — {sentence}");
                assert_eq!(answer["sources"], json!([]));
                assert!(answer["answer"].is_null());
            }
        }
    };
    check("What is the courier fee?", "The courier fee is £32.", &[
        "The courier fee is [REDACTED]. The deposit is £32.",
        "The courier fee is waived if the order is over £32.",
        "The courier fee was £32 before the increase.",
        "The courier fee is under review, a £32 deposit is required.",
        "The courier fee is £32 for members. The courier fee is £90 for visitors.",
        "A £32 voucher cannot cover the courier fee.",
        "Courier fee: £32? Please confirm.",
        "The courier fee is expected to be £32.",
        "The courier fee includes a £32 customs duty.",
        "The courier fee is yet to be determined. The disputed fee of £32 was for delivery by taxi."
    ]);
    check(
        "How many tents are available?",
        "There are 26 tents available.",
        &[
            "Tents are available for 26 nights.",
            "Tents are available after 26 May.",
            "Tents are available in room 26.",
            "Tents are available for £26.",
            "26 tents were available last summer.",
            "Of the 26 tents, none are available.",
            "26 tents are available?",
        ],
    );
    check(
        "When does the licence expire?",
        "The licence expires on 17 March 2027.",
        &[
            "The licence might expire on 17 March 2027.",
            "Check on Monday whether the licence has expired.",
            "No licence expires on 17 March 2027.",
            "Notice from 17 March 2027: the licence expires soon.",
            "The licence expired on 17 March 2027 and was renewed.",
            "The licence expiry is not shown on the 2027 form.",
        ],
    );
    check(
        "Where is the bike rack?",
        "The bike rack is beside the east gate.",
        &[
            "At noon, the bike rack is inspected.",
            "The bike rack is at an unknown location.",
            "The bike rack is not at the east gate.",
            "The bike rack is moved from the west entrance every Friday.",
            "If the bike rack is by the door, call the guard.",
        ],
    );
    check(
        "What is the membership code?",
        "The membership code is KD-29.",
        &[
            "Please request your membership code by 2026.",
            "Use FORM-4 to apply for a membership code.",
            "The membership code is not AB-22.",
            "The membership code changed on 12-09-2026.",
        ],
    );
}

#[test]
fn translated_and_unknown_placeholders_are_not_evidence() {
    use local_intelligence_retrieval::contains_mask;
    for mask in [
        "[removed]",
        "[masqué]",
        "[OCULTA]",
        "［REM O VED］",
        "[Entfernt]",
        "<REDACTED>",
        "【非公開】",
        "[WITHHELD_VALUE]",
        "[…]",
    ] {
        assert!(contains_mask(&format!("Code: {mask}.")), "{mask}");
    }
    for plain in [
        "Purchase amount [USD] 32",
        "See [23] for details",
        "The interval is [4, 7].",
    ] {
        assert!(!contains_mask(plain));
    }
}
