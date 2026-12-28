//! Byte-level BPE for profiles whose merged IDs follow merge rank.
use local_intelligence::Error;
use serde::Deserialize;
use std::{collections::HashMap, fs, path::Path};

#[derive(Deserialize)]
struct TokenizerFile {
    model: Bpe,
}

#[derive(Deserialize)]
struct Bpe {
    vocab: HashMap<String, usize>,
    merges: Vec<String>,
}

// GPT-2 keeps printable bytes and remaps others into U+0100 and up.
pub fn alphabet() -> impl Iterator<Item = (u8, char)> {
    let mut next = 256;
    (0..=u8::MAX).map(move |byte| {
        let code = match byte {
            33..=126 | 161..=172 | 174..=255 => byte as u32,
            _ => {
                next += 1;
                next - 1
            }
        };
        (byte, char::from_u32(code).unwrap())
    })
}

pub struct Merges(HashMap<(usize, usize), usize>);

impl Merges {
    pub fn load(path: &Path, first_merge: usize) -> Result<(HashMap<String, usize>, Self), Error> {
        let data = fs::read(path).map_err(|e| Error::Engine(e.to_string()))?;
        let TokenizerFile {
            model: Bpe { vocab, merges },
        } = serde_json::from_slice(&data).map_err(|e| Error::Engine(e.to_string()))?;
        let invalid = || Error::Invalid("Invalid byte-level BPE tokenizer");
        let mut pairs = HashMap::with_capacity(merges.len());
        for (rank, pair) in merges.iter().enumerate() {
            let (left, right) = pair.split_once(' ').ok_or_else(invalid)?;
            let id = *vocab.get(&format!("{left}{right}")).ok_or_else(invalid)?;
            if id != rank + first_merge {
                return Err(invalid());
            }
            pairs.insert(
                (
                    *vocab.get(left).ok_or_else(invalid)?,
                    *vocab.get(right).ok_or_else(invalid)?,
                ),
                id,
            );
        }
        Ok((vocab, Self(pairs)))
    }

    pub fn append(&self, mut symbols: Vec<usize>, ids: &mut Vec<i64>) {
        // Merge all non-overlapping occurrences of the lowest rank,
        // then reconsider the newly formed neighbours.
        while let Some((id, pair)) = symbols
            .windows(2)
            .filter_map(|w| self.0.get(&(w[0], w[1])).map(|&id| (id, (w[0], w[1]))))
            .min()
        {
            let mut read = 0;
            let mut write = 0;
            while read < symbols.len() {
                if symbols[read] == pair.0 && symbols.get(read + 1) == Some(&pair.1) {
                    symbols[write] = id;
                    read += 2;
                } else {
                    symbols[write] = symbols[read];
                    read += 1;
                }
                write += 1;
            }
            symbols.truncate(write);
        }
        ids.extend(symbols.into_iter().map(|id| id as i64));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_nonoverlapping_pairs_in_rank_order_within_each_piece() {
        let merges = Merges(HashMap::from([((1, 1), 3), ((1, 2), 4), ((3, 3), 5)]));
        let mut ids = vec![1];
        merges.append(vec![1, 1, 1, 1, 1, 2], &mut ids);
        assert_eq!(ids, [1, 5, 4]);
    }
}
