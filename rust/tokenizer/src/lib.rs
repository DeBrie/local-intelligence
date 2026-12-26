//! WordPiece preprocessing shared by the on-device BERT family.
//! Offsets refer to the original text, even when lowercasing changes its length.

use std::{collections::HashMap, fs, path::Path};
use unicode_general_category::{get_general_category, GeneralCategory::*};

#[cfg(feature = "bindings")]
uniffi::setup_scaffolding!();

const MAX_WORD_LENGTH: usize = 200;
// Bound all four output allocations, including for untrusted binding callers.
const MAX_SEQUENCE_LENGTH: usize = 1 << 20;

#[derive(Debug, thiserror::Error)]
#[cfg_attr(feature = "bindings", derive(uniffi::Error))]
pub enum TokenizerError {
    #[error("Could not read the vocabulary: {reason}")]
    ReadVocabulary { reason: String },
    #[error("Invalid vocabulary: {reason}")]
    InvalidVocabulary { reason: String },
    #[error("Sequence length must be 1..=1048576, with at least two slots for special tokens")]
    InvalidLength,
    #[error("Text is too long for 32-bit offsets")]
    TextTooLong,
    #[error("Input exceeds the model sequence length")]
    Truncated,
}

/// Fixed-size model inputs. Continuation tokens map to the entire source word.
/// Start and end are UTF-16 code unit offsets, with an exclusive end. Padding
/// and special tokens have -1 in both offset arrays.
#[derive(Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "bindings", derive(uniffi::Record))]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct Tokenized {
    pub input_ids: Vec<i32>,
    pub attention_mask: Vec<i32>,
    pub token_to_char_start: Vec<i32>,
    pub token_to_char_end: Vec<i32>,
    /// Includes special tokens but excludes padding.
    pub token_count: u32,
    /// True only when a non-padding input token was discarded.
    pub truncated: bool,
}

impl Tokenized {
    fn push(&mut self, id: i32, start: i32, end: i32) {
        self.input_ids.push(id);
        self.attention_mask.push(1);
        self.token_to_char_start.push(start);
        self.token_to_char_end.push(end);
        self.token_count += 1;
    }
}

#[derive(Debug)]
#[cfg_attr(feature = "bindings", derive(uniffi::Object))]
pub struct WordPieceTokenizer {
    words: HashMap<String, i32>,
    continuations: HashMap<String, i32>,
    unknown: i32,
    cls: i32,
    sep: i32,
    pad: i32,
}

impl WordPieceTokenizer {
    pub fn from_file(path: impl AsRef<Path>) -> Result<Self, TokenizerError> {
        let contents =
            fs::read_to_string(path).map_err(|error| TokenizerError::ReadVocabulary {
                reason: error.to_string(),
            })?;
        Self::from_vocab(&contents)
    }

    /// The zero-based line number is the model's token ID. Blank lines still
    /// take up an ID, and CRLF line endings are accepted.
    pub fn from_vocab(vocab: &str) -> Result<Self, TokenizerError> {
        let mut words = HashMap::new();
        let mut continuations = HashMap::new();
        for (index, token) in vocab.trim_start_matches('\u{feff}').lines().enumerate() {
            if token.is_empty() {
                continue;
            }
            let id = i32::try_from(index).map_err(|_| TokenizerError::InvalidVocabulary {
                reason: "too many entries".into(),
            })?;
            let previous = match token.strip_prefix("##") {
                Some(piece) => continuations.insert(piece.to_owned(), id),
                None => words.insert(token.to_owned(), id),
            };
            if previous.is_some() {
                return Err(TokenizerError::InvalidVocabulary {
                    reason: format!("duplicate entry at line {}", index + 1),
                });
            }
        }
        let required = |token: &str| {
            words
                .get(token)
                .copied()
                .ok_or_else(|| TokenizerError::InvalidVocabulary {
                    reason: format!("missing {token}"),
                })
        };
        Ok(Self {
            unknown: required("[UNK]")?,
            cls: required("[CLS]")?,
            sep: required("[SEP]")?,
            pad: required("[PAD]")?,
            words,
            continuations,
        })
    }

    /// Return a padded sequence. Reserve room for [SEP] even if a word is cut
    /// midway through its subword tokens. For PII use `tokenize_strict`.
    pub fn tokenize(
        &self,
        text: &str,
        max_length: usize,
        add_special_tokens: bool,
    ) -> Result<Tokenized, TokenizerError> {
        if !(1..=MAX_SEQUENCE_LENGTH).contains(&max_length)
            || (add_special_tokens && max_length < 2)
        {
            return Err(TokenizerError::InvalidLength);
        }
        if text.len() > i32::MAX as usize {
            return Err(TokenizerError::TextTooLong);
        }

        let mut output = Tokenized::default();
        if add_special_tokens {
            output.push(self.cls, -1, -1);
        }
        let limit = max_length - usize::from(add_special_tokens);
        let mut pieces = Vec::new();
        let mut offset = 0;
        let mut chars = text.char_indices().peekable();
        while let Some((start, ch)) = chars.next() {
            let from = offset;
            offset += ch.len_utf16() as i32;
            if ch.is_whitespace() {
                continue;
            }
            if output.input_ids.len() == limit {
                output.truncated = true;
                break;
            }

            // Punctuation forms a single token. Other characters form words.
            if !is_punctuation(ch) {
                while let Some((_, next)) =
                    chars.next_if(|&(_, c)| !c.is_whitespace() && !is_punctuation(c))
                {
                    offset += next.len_utf16() as i32;
                }
            }
            let end = chars.peek().map_or(text.len(), |&(index, _)| index);
            pieces.clear();
            if !self.split_word(&text[start..end], &mut pieces) {
                // A failed suffix invalidates *all* earlier pieces of the word.
                pieces.clear();
                pieces.push(self.unknown);
            }
            for &id in &pieces {
                if output.input_ids.len() == limit {
                    output.truncated = true;
                    break;
                }
                output.push(id, from, offset);
            }
            if output.truncated {
                break;
            }
        }
        if add_special_tokens {
            output.push(self.sep, -1, -1);
        }
        output.input_ids.resize(max_length, self.pad);
        output.attention_mask.resize(max_length, 0);
        output.token_to_char_start.resize(max_length, -1);
        output.token_to_char_end.resize(max_length, -1);
        Ok(output)
    }

    /// Refuse partial scans of sensitive text. The model's length includes
    /// [CLS] and [SEP], so a 512-token model can accept 510 content tokens.
    pub fn tokenize_strict(
        &self,
        text: &str,
        max_length: usize,
    ) -> Result<Tokenized, TokenizerError> {
        let result = self.tokenize(text, max_length, true)?;
        if result.truncated {
            return Err(TokenizerError::Truncated);
        }
        Ok(result)
    }

    fn split_word(&self, word: &str, pieces: &mut Vec<i32>) -> bool {
        // Avoid allocating an unbounded lowercase copy of long unbroken input.
        if word.encode_utf16().take(MAX_WORD_LENGTH + 1).count() > MAX_WORD_LENGTH {
            return false;
        }
        let normalized = word.to_lowercase();
        if normalized.encode_utf16().count() > MAX_WORD_LENGTH {
            return false;
        }
        let mut remainder = normalized.as_str();
        let mut table = &self.words;
        while !remainder.is_empty() {
            let mut prefix = remainder;
            loop {
                if let Some(&id) = table.get(prefix) {
                    pieces.push(id);
                    remainder = &remainder[prefix.len()..];
                    table = &self.continuations;
                    break;
                }
                // Remove one Unicode scalar, never part of a UTF-8 sequence.
                let mut shorter = prefix.chars();
                shorter.next_back();
                prefix = shorter.as_str();
                if prefix.is_empty() {
                    return false;
                }
            }
        }
        true
    }
}

fn is_punctuation(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_punctuation();
    }
    matches!(
        get_general_category(c),
        ConnectorPunctuation
            | DashPunctuation
            | OpenPunctuation
            | ClosePunctuation
            | InitialPunctuation
            | FinalPunctuation
            | OtherPunctuation
    )
}

#[cfg(feature = "bindings")]
#[uniffi::export]
impl WordPieceTokenizer {
    #[uniffi::constructor]
    pub fn load(path: String) -> Result<std::sync::Arc<Self>, TokenizerError> {
        Self::from_file(path).map(std::sync::Arc::new)
    }

    pub fn encode(
        &self,
        text: &str,
        max_length: u32,
        add_special_tokens: bool,
    ) -> Result<Tokenized, TokenizerError> {
        self.tokenize(text, max_length as usize, add_special_tokens)
    }

    pub fn encode_strict(&self, text: &str, max_length: u32) -> Result<Tokenized, TokenizerError> {
        self.tokenize_strict(text, max_length as usize)
    }
}
