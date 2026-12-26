use local_intelligence_tokenizer::{TokenizerError, WordPieceTokenizer};

const VOCAB: &str = include_str!("../fixtures/vocab.txt");

fn tokenizer() -> WordPieceTokenizer {
    WordPieceTokenizer::from_vocab(VOCAB).unwrap()
}

#[test]
fn words_and_punctuation_use_original_utf16_offsets() {
    let output = tokenizer().tokenize("😀 John—playing!", 9, true).unwrap();
    assert_eq!(output.input_ids, [2, 1, 14, 11, 8, 9, 7, 3, 0]);
    assert_eq!(output.attention_mask, [1, 1, 1, 1, 1, 1, 1, 1, 0]);
    assert_eq!(output.token_to_char_start, [-1, 0, 3, 7, 8, 8, 15, -1, -1]);
    assert_eq!(output.token_to_char_end, [-1, 2, 7, 8, 15, 15, 16, -1, -1]);
    assert_eq!(output.token_count, 8);
    assert!(!output.truncated);
}

#[test]
fn lowercasing_can_expand_a_word_without_moving_source_offsets() {
    let result = tokenizer().tokenize("İ\tJOHN", 3, false).unwrap();
    assert_eq!(result.input_ids, [15, 16, 14]);
    assert_eq!(result.token_to_char_start, [0, 0, 2]);
    assert_eq!(result.token_to_char_end, [1, 1, 6]);
}

#[test]
fn greedy_subwords_and_all_or_nothing_unknowns() {
    let tokens = tokenizer().tokenize("playings playx áé", 6, false).unwrap();
    assert_eq!(tokens.input_ids, [8, 9, 10, 1, 19, 20]);
    assert!(!tokens.truncated);
    let long = tokenizer().tokenize(&"a".repeat(201), 2, false).unwrap();
    assert_eq!(long.input_ids, [1, 0]);
}

#[test]
fn padding_preserves_vocabulary_indices_and_line_endings() {
    let vocab = "\u{feff}[UNK]\r\n\r\n[PAD]\r\n[CLS]\r\n[SEP]\r\n";
    let tok = WordPieceTokenizer::from_vocab(vocab).unwrap();
    assert_eq!(
        tok.tokenize("  \n\t", 4, true).unwrap().input_ids,
        [3, 4, 2, 2]
    );
    let empty = tok.tokenize("", 2, false).unwrap();
    assert_eq!(empty.input_ids, [2, 2]);
    assert_eq!(empty.attention_mask, [0, 0]);
    assert_eq!(empty.token_count, 0);
}

#[test]
fn rejects_unsafe_lengths_and_malformed_vocabularies() {
    let tok = tokenizer();
    for (length, special) in [(0, false), (1, true), (usize::MAX, false)] {
        assert!(matches!(
            tok.tokenize("x", length, special),
            Err(TokenizerError::InvalidLength)
        ));
    }
    for vocab in ["", "[UNK]\n[PAD]", &format!("{VOCAB}world")] {
        assert!(matches!(
            WordPieceTokenizer::from_vocab(vocab),
            Err(TokenizerError::InvalidVocabulary { .. })
        ));
    }
    assert!(matches!(
        WordPieceTokenizer::from_file(""),
        Err(TokenizerError::ReadVocabulary { .. })
    ));
}

#[test]
fn pii_never_accepts_a_partial_scan() {
    let tok = tokenizer();
    let exact = "hello ".repeat(510);
    assert_eq!(tok.tokenize_strict(&exact, 512).unwrap().token_count, 512);
    assert!(matches!(
        tok.tokenize_strict(&(exact + "hello"), 512),
        Err(TokenizerError::Truncated)
    ));
    let cut = tok.tokenize("playing", 3, true).unwrap();
    assert!(cut.truncated);
    assert_eq!(cut.input_ids, [2, 8, 3]);
    assert!(tok.tokenize_strict("playing", 3).is_err());
    assert!(!tok.tokenize(" \t", 2, true).unwrap().truncated);
    assert!(tok.tokenize("!", 2, true).unwrap().truncated);
}
