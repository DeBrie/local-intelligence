use crate::{validate_table, Error, Hybrid, Result};
use rusqlite::{params, params_from_iter, Connection};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

/// A compact offline index for text. Sparse term vectors avoid downloading an
/// embedding model. Each document's passages and postings change atomically.
pub struct Rag {
    pub(crate) db: crate::database::Database,
    pub(crate) table: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Passage {
    pub id: String,
    pub chunk: usize,
    pub text: String,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub metadata: Value,
    pub similarity: f64,
}

#[derive(Debug, Serialize)]
pub struct Answer {
    pub status: &'static str,
    pub answer: Option<String>,
    pub sources: Vec<Passage>,
}

#[derive(Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RetrievalOptions {
    pub limit: usize,
    pub min_similarity: f64,
    pub max_context_chars: usize,
}

impl Default for RetrievalOptions {
    fn default() -> Self {
        Self {
            limit: 3,
            min_similarity: 0.0,
            max_context_chars: 4096,
        }
    }
}

pub(crate) fn terms(text: &str) -> BTreeMap<String, f64> {
    let mut counts = BTreeMap::<String, f64>::new();
    for token in text.to_lowercase().split(|c: char| !c.is_alphanumeric()) {
        if matches!(
            token,
            "" | "a"
                | "an"
                | "and"
                | "are"
                | "be"
                | "can"
                | "do"
                | "does"
                | "for"
                | "how"
                | "i"
                | "in"
                | "is"
                | "it"
                | "of"
                | "on"
                | "or"
                | "the"
                | "to"
                | "what"
                | "when"
                | "where"
                | "which"
                | "who"
                | "with"
        ) {
            continue;
        }
        *counts.entry(token.to_owned()).or_default() += 1.;
    }
    let norm = counts.values().map(|n| n * n).sum::<f64>().sqrt();
    for n in counts.values_mut() {
        *n /= norm;
    }
    counts
}

// Split on whitespace where possible. Hard-split oversized words at Unicode
// scalar boundaries, matching Array.from(text) in the React Native client.
struct Piece<'a> {
    text: &'a str,
    cut_start: bool,
    cut_end: bool,
}

fn chunks(mut text: &str, size: usize, prefer_sentences: bool) -> impl Iterator<Item = Piece<'_>> {
    let mut cut_start = false;
    std::iter::from_fn(move || {
        text = text.trim_start();
        if text.is_empty() {
            return None;
        }
        let end = match text.char_indices().nth(size) {
            Some((i, c)) if !c.is_whitespace() => text[..i].rfind(char::is_whitespace).unwrap_or(i),
            Some((i, _)) => i,
            None => text.len(),
        };
        // Hybrid chunks have a tight token budget. Keep a full following
        // sentence together whenever a natural break exists in this window.
        let end = if prefer_sentences && end < text.len() {
            text[..end]
                .char_indices()
                .rev()
                .find_map(|(i, c)| {
                    let next = i + c.len_utf8();
                    match c {
                        '。' | '！' | '？' => Some(next),
                        '.' | '!' | '?' if text[next..].starts_with(char::is_whitespace) => {
                            Some(next)
                        }
                        '\n' | '\r' => Some(i),
                        _ => None,
                    }
                })
                .unwrap_or(end)
        } else {
            end
        };
        let (part, rest) = text.split_at(end);
        // Remember boundaries before trimming whitespace. A cut through
        // a sentence (especially a number or qualification) cannot be
        // treated as evidence for a complete claim in a strict answer.
        let body = part.trim_end();
        let next = rest.trim_start();
        let space = &text[body.len()..text.len() - next.len()];
        let boundary = space.contains(['\r', '\n'])
            || (body.ends_with(['.', ';', '?', '!']) && !space.is_empty())
            || body.ends_with(['。', '？', '！']);
        let cut_end = !next.is_empty() && !boundary;
        text = next;
        let piece = Piece {
            text: body,
            cut_start,
            cut_end,
        };
        cut_start = cut_end;
        Some(piece)
    })
}

impl Rag {
    pub fn open(path: impl AsRef<Path>, table: &str) -> Result<Self> {
        Self::open_with(table, || crate::database::Database::plain(path))
    }

    /// Accept the same plaintext string or encrypted location as the JSON dispatcher.
    pub fn open_location(location: &Value, table: &str) -> Result<Self> {
        Self::open_with(table, || {
            crate::database::Database::open(location, Path::new(""), false)
        })
    }

    pub(crate) fn open_with(
        table: &str,
        open: impl FnOnce() -> Result<crate::database::Database>,
    ) -> Result<Self> {
        validate_table(table)?;
        crate::vector::register_vec()?;
        let mut db = open()?;
        let version = db.schema_version()?;
        let tx = db.write()?.transaction()?;
        tx.execute_batch(&format!(
            "CREATE TABLE IF NOT EXISTS {table} (
              doc_id TEXT NOT NULL, chunk INTEGER NOT NULL, text TEXT NOT NULL, metadata TEXT,
              PRIMARY KEY(doc_id,chunk)
             );
             CREATE TABLE IF NOT EXISTS {table}_terms (
              doc_id TEXT NOT NULL, chunk INTEGER NOT NULL, term TEXT NOT NULL, weight REAL NOT NULL,
              PRIMARY KEY(doc_id,chunk,term)
             );
             CREATE INDEX IF NOT EXISTS {table}_term ON {table}_terms(term);"
        ))?;
        tx.commit()?;
        db.save_schema_changes(version)?;
        Ok(Self {
            db,
            table: table.to_owned(),
        })
    }

    pub fn index(
        &mut self,
        id: &str,
        text: &str,
        metadata: Value,
        chunk_size: usize,
    ) -> Result<usize> {
        self.index_parts(id, [(text, metadata)], chunk_size, None)
    }

    /// Keep a whole document under one ID. Blanks retain their page numbers,
    /// but contribute no chunks. Replacements never leave stale pages behind.
    pub fn index_pages(&mut self, id: &str, pages: &[String], chunk_size: usize) -> Result<usize> {
        self.index_pages_with(id, pages, chunk_size, None)
    }

    pub fn index_pages_with(
        &mut self,
        id: &str,
        pages: &[String],
        chunk_size: usize,
        hybrid: Option<&mut Hybrid<'_>>,
    ) -> Result<usize> {
        self.index_parts(
            id,
            pages
                .iter()
                .enumerate()
                .map(|(i, page)| (page.as_str(), serde_json::json!({"page": i+1}))),
            chunk_size,
            hybrid,
        )
    }

    pub(crate) fn index_parts<'a>(
        &mut self,
        id: &str,
        parts: impl IntoIterator<Item = (&'a str, Value)>,
        chunk_size: usize,
        mut hybrid: Option<&mut Hybrid<'_>>,
    ) -> Result<usize> {
        if id.trim().is_empty() || chunk_size == 0 {
            return Err(Error::Invalid(
                "Expected nonempty document id, text and positive chunkSize",
            ));
        }
        // Keep hybrid chunks below MiniLM’s 254 content-token budget even
        // for dense punctuation or text without whitespace.
        let prefer_sentences = hybrid.is_some();
        let chunk_size = if prefer_sentences {
            chunk_size.min(240)
        } else {
            chunk_size
        };
        let parts: Vec<_> = parts
            .into_iter()
            .map(|(text, meta)| (text, (!meta.is_null()).then(|| meta.to_string())))
            .collect();
        let passages = || {
            parts.iter().flat_map(|(text, meta)| {
                chunks(text, chunk_size, prefer_sentences).map(move |chunk| (chunk, meta))
            })
        };
        if passages().next().is_none() {
            return Err(Error::Invalid(
                "Expected nonempty document id, text and positive chunkSize",
            ));
        }
        // Do the expensive inference outside the SQLite write transaction.
        let embeddings = hybrid
            .as_mut()
            .map(|engine| {
                passages()
                    .map(|(piece, _)| engine.vector(piece.text))
                    .collect::<Result<Vec<_>>>()
            })
            .transpose()?;
        let t = &self.table;
        let tx = self.db.write()?.transaction()?;
        delete(&tx, t, id)?;
        let mut count = 0;
        {
            let mut add = tx.prepare(&format!(
                "INSERT INTO {t}(doc_id,chunk,text,metadata) VALUES(?,?,?,?)"
            ))?;
            let mut posting = tx.prepare(&format!(
                "INSERT INTO {t}_terms(doc_id,chunk,term,weight) VALUES(?,?,?,?)"
            ))?;
            let mut dense = if let (Some(engine), Some(vectors)) = (hybrid, embeddings) {
                let width = vectors[0].len();
                if vectors.iter().any(|v| v.len() != width) {
                    return Err(Error::Invalid("Inconsistent hybrid embedding dimensions"));
                }
                Some((engine.writer(&tx, t, width)?, vectors))
            } else {
                None
            };
            for (piece, metadata) in passages() {
                let chunk = piece.text;
                add.execute(params![id, count, chunk, metadata])?;
                // These keys cannot be produced by either tokenizer. Keeping
                // them with postings makes replace, delete and backup atomic.
                for (cut, flag) in [(piece.cut_start, ":!start"), (piece.cut_end, ":!end")] {
                    if cut {
                        posting.execute(params![id, count, flag, 0.0])?;
                    }
                }
                let literal = terms(chunk);
                for (term, weight) in &literal {
                    posting.execute(params![id, count, term, weight])?;
                }
                // A colon cannot occur in a literal token. Store only additional
                // normalized aliases, in the same transaction as the source.
                // Their zero weight preserves the original cosine similarity.
                for key in crate::grounding::evidence_keys(chunk) {
                    if !literal.contains_key(&key) {
                        posting.execute(params![id, count, format!(":{key}"), 0.0])?;
                    }
                }
                if let Some((writer, vectors)) = &mut dense {
                    writer.insert(id, count, chunk, &vectors[count])?;
                }
                count += 1;
            }
        }
        tx.commit()?;
        self.db.save()?;
        Ok(count)
    }

    pub fn remove(&mut self, id: &str) -> Result<bool> {
        let tx = self.db.write()?.transaction()?;
        let removed = delete(&tx, &self.table, id)?;
        tx.commit()?;
        self.db.save()?;
        Ok(removed)
    }

    /// Clear all documents, postings and linked hybrid rows in this table.
    pub fn clear(&mut self) -> Result<()> {
        let t = &self.table;
        let tx = self.db.write()?.transaction()?;
        tx.execute_batch(&format!("DELETE FROM {t}_terms; DELETE FROM {t};"))?;
        tx.commit()?;
        self.db.save()
    }

    pub fn stats(&self) -> Result<Value> {
        let t = &self.table;
        let (documents, chunks): (usize, usize) = self.db.read()?.query_row(
            &format!("SELECT count(DISTINCT doc_id), count(*) FROM {t}"),
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok(serde_json::json!({"tableName":t, "documents":documents, "chunks":chunks}))
    }

    /// Cosine similarity over normalized term frequencies with a bounded context.
    pub fn retrieve(&self, question: &str, options: RetrievalOptions) -> Result<Vec<Passage>> {
        self.retrieve_candidates(question, options, false)
    }

    pub(crate) fn retrieve_candidates(
        &self,
        question: &str,
        options: RetrievalOptions,
        strict: bool,
    ) -> Result<Vec<Passage>> {
        self.retrieve_scoped(question, options, strict, None)
    }

    pub(crate) fn retrieve_scoped(
        &self,
        question: &str,
        options: RetrievalOptions,
        strict: bool,
        scope: Option<&str>,
    ) -> Result<Vec<Passage>> {
        if !(0.0..=1.0).contains(&options.min_similarity) {
            return Err(Error::Invalid("minSimilarity must be between zero and one"));
        }
        let mut query = terms(question);
        if query.is_empty() || options.limit == 0 || options.max_context_chars == 0 {
            return Ok(vec![]);
        }
        if query.len() > 400 {
            return Err(Error::Invalid("Question exceeds 400 unique terms"));
        }
        // Strict questions can match an inflected, OCR-damaged or unspaced
        // term even with zero literal overlap. These postings only select
        // candidates. StrictQuery checks actual sentences before quoting.
        let order = if strict && options.min_similarity == 0.0 {
            for key in crate::grounding::evidence_keys(question)
                .into_iter()
                .take(400)
            {
                query.insert(format!(":{key}"), 0.);
                query.entry(key).or_insert(0.);
            }
            "COUNT(*) DESC, score DESC"
        } else {
            "score DESC"
        };
        let t = &self.table;
        let placeholders = vec!["(?,?)"; query.len()].join(",");
        let mut values = Vec::<rusqlite::types::Value>::new();
        for (term, weight) in query {
            values.push(term.into());
            values.push(weight.into());
        }
        let filter = if let Some(ids) = scope {
            values.push(ids.to_owned().into());
            "WHERE d.doc_id IN (SELECT value FROM json_each(?))"
        } else {
            ""
        };
        values.push(options.min_similarity.into());
        values.push(
            i64::try_from(options.limit)
                .map_err(|_| Error::Invalid("Invalid limit"))?
                .into(),
        );
        let edges = edge_columns(t, strict);
        let mut stmt = self.db.read()?.prepare(&format!(
            "WITH query(term, weight) AS (VALUES {placeholders})
             SELECT d.doc_id, d.chunk, d.text, d.metadata, SUM(q.weight * p.weight) AS score {edges}
             FROM query q JOIN {t}_terms p ON p.term=q.term
             JOIN main.{t} d ON p.doc_id=d.doc_id AND p.chunk=d.chunk
             {filter}
             GROUP BY d.doc_id,d.chunk HAVING score>=?
             ORDER BY {order},d.doc_id,d.chunk LIMIT ?"
        ))?;
        let mut rows = stmt.query(params_from_iter(values))?;
        let mut passages = Vec::new();
        let mut left = options.max_context_chars;
        while left > 0 {
            let Some(row) = rows.next()? else {
                break;
            };
            let text: String = row.get(2)?;
            let text = if strict {
                complete_statements(&text, row.get(5)?, row.get(6)?)
            } else {
                &text
            };
            if text.is_empty() {
                continue;
            }
            let text: String = text.chars().take(left).collect();
            left -= text.chars().count();
            let raw: Option<String> = row.get(3)?;
            passages.push(Passage {
                id: row.get(0)?,
                chunk: row.get(1)?,
                text,
                metadata: raw
                    .map(|s| serde_json::from_str(&s))
                    .transpose()?
                    .unwrap_or(Value::Null),
                similarity: row.get::<_, f64>(4)?.clamp(0., 1.),
            });
        }
        Ok(passages)
    }

    /// The no-model fallback returns verbatim evidence. For model generation use
    /// answer_with and pass the supplied context to the application's local model.
    pub fn answer(&self, question: &str, options: RetrievalOptions) -> Result<Answer> {
        Ok(Answer::extracts(self.retrieve(question, options)?))
    }

    pub fn answer_with(
        &self,
        question: &str,
        options: RetrievalOptions,
        generate: impl FnOnce(&str, &[Passage]) -> Result<String>,
    ) -> Result<Answer> {
        let sources = self.retrieve(question, options)?;
        if sources.is_empty() {
            return Ok(Answer {
                status: "no_match",
                answer: None,
                sources,
            });
        }
        let answer = generate(question, &sources)?;
        Ok(Answer {
            status: "ok",
            answer: Some(answer),
            sources,
        })
    }
}

pub(crate) fn edge_columns(t: &str, strict: bool) -> String {
    if strict {
        format!(", EXISTS(SELECT 1 FROM {t}_terms f WHERE f.doc_id=d.doc_id AND f.chunk=d.chunk AND f.term=':!start'),
                       EXISTS(SELECT 1 FROM {t}_terms f WHERE f.doc_id=d.doc_id AND f.chunk=d.chunk AND f.term=':!end')")
    } else {
        String::new()
    }
}

pub(crate) fn complete_statements(text: &str, cut_start: bool, cut_end: bool) -> &str {
    if !cut_start && !cut_end {
        return text;
    }
    let mut statements = crate::grounding::sentences(text);
    let start = if cut_start {
        statements.next().map_or(0, str::len)
    } else {
        0
    };
    let end = if cut_end {
        statements
            .last()
            .map_or(start, |last| text.len() - last.len())
    } else {
        text.len()
    };
    text[start..end].trim()
}

fn delete(db: &Connection, table: &str, id: &str) -> Result<bool> {
    db.execute(&format!("DELETE FROM {table}_terms WHERE doc_id=?"), [id])?;
    Ok(db.execute(&format!("DELETE FROM {table} WHERE doc_id=?"), [id])? > 0)
}

impl Answer {
    /// Format passages in their final order, numbering citations from one.
    pub fn extracts(sources: Vec<Passage>) -> Self {
        let answer = (!sources.is_empty()).then(|| {
            sources
                .iter()
                .enumerate()
                .map(|(i, s)| format!("[{}] {}", i + 1, s.text))
                .collect::<Vec<_>>()
                .join("\n")
        });
        Self {
            status: if answer.is_some() { "ok" } else { "no_match" },
            answer,
            sources,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hybrid_chunks_keep_complete_sentences_when_they_fit() {
        let input = "All aboard. The next ferry costs £4.50. 登船。Next!";
        let parts: Vec<_> = chunks(input, 27, true).collect();
        assert_eq!(
            parts.iter().map(|p| p.text).collect::<Vec<_>>(),
            ["All aboard.", "The next ferry costs £4.50.", "登船。Next!"]
        );
        assert!(parts.iter().all(|p| !p.cut_start && !p.cut_end));
        let pieces: Vec<_> = chunks("A very long sentence.", 6, true).collect();
        assert!(pieces[0].cut_end && pieces[1].cut_start);
    }

    #[test]
    fn strict_aliases_do_not_change_regular_search_or_bypass_thresholds() {
        let mut rag = Rag::open(":memory:", "demo").unwrap();
        rag.index("record", "The subscriptions expired.", Value::Null, 200)
            .unwrap();
        let query = "subscription expiry";
        assert!(rag
            .retrieve(query, RetrievalOptions::default())
            .unwrap()
            .is_empty());
        let strict = |rag: &Rag, min_similarity| {
            rag.retrieve_candidates(
                query,
                RetrievalOptions {
                    min_similarity,
                    ..Default::default()
                },
                true,
            )
            .unwrap()
        };
        let hits = strict(&rag, 0.);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].similarity, 0.);
        assert!(strict(&rag, 0.01).is_empty());
        rag.index("record", "Unrelated", Value::Null, 200).unwrap();
        assert!(strict(&rag, 0.).is_empty());
    }

    #[test]
    fn strict_candidates_handle_ocr_cjk_and_unicode_without_rewriting_text() {
        let mut rag = Rag::open(":memory:", "demo").unwrap();
        for (i, (query, original)) in [
            ("total", "T0tal €34"),
            ("開館時間", "開館時間は午前九時です。"),
            ("café", "cafe\u{301}"),
        ]
        .into_iter()
        .enumerate()
        {
            rag.index(
                &i.to_string(),
                original,
                serde_json::json!({"page": i + 1}),
                100,
            )
            .unwrap();
            let hits = rag
                .retrieve_candidates(query, RetrievalOptions::default(), true)
                .unwrap();
            assert_eq!(hits.len(), 1);
            assert_eq!(hits[0].text, original);
            assert_eq!(hits[0].metadata["page"], i + 1);
            rag.remove(&i.to_string()).unwrap();
            assert!(rag
                .retrieve_candidates(query, RetrievalOptions::default(), true)
                .unwrap()
                .is_empty());
        }
    }
    #[test]
    fn strict_hybrid_drops_clipped_statements_before_reranking() {
        let mut rag = Rag::open(":memory:", "demo").unwrap();
        let mut engine = Hybrid {
            fingerprint: "test",
            embed: &mut |_| Ok(vec![1., 0.]),
            rerank: false,
        };
        let claim = "The payout is £25";
        rag.index_pages_with(
            "doc",
            &[format!("{claim} per day")],
            claim.chars().count(),
            Some(&mut engine),
        )
        .unwrap();
        assert_eq!(
            rag.retrieve_hybrid("payout", RetrievalOptions::default(), &mut engine)
                .unwrap()[0]
                .text,
            claim
        );
        assert!(rag
            .retrieve_hybrid_candidates("payout", RetrievalOptions::default(), &mut engine, true)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn strict_search_never_quotes_artificial_chunk_edges() {
        let mut rag = Rag::open(":memory:", "demo").unwrap();
        let query = || RetrievalOptions::default();
        let claim = "The maximum payout is £25";
        rag.index(
            "a",
            &format!("{claim} per person unless the trip is delayed."),
            Value::Null,
            claim.chars().count(),
        )
        .unwrap();
        assert_eq!(rag.retrieve("payout", query()).unwrap()[0].text, claim);
        assert!(rag
            .retrieve_candidates("payout", query(), true)
            .unwrap()
            .is_empty());
        rag.index_pages(
            "a",
            &[claim.into(), "More conditions on another page.".into()],
            claim.chars().count(),
        )
        .unwrap();
        assert_eq!(
            rag.retrieve_candidates("payout", query(), true).unwrap()[0].text,
            claim
        );
        assert_eq!(
            complete_statements("partial. A full statement. Another cut", true, true),
            "A full statement."
        );
        assert_eq!(complete_statements("one fragment", true, true), "");
    }
}
