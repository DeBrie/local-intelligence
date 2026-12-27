use crate::{validate_table, Error, Hybrid, Result};
use rusqlite::{params, params_from_iter, Connection};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

/// A compact offline index for text. Sparse term vectors avoid downloading an
/// embedding model. Each document's passages and postings change atomically.
pub struct Rag {
    pub(crate) db: Connection,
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
fn chunks(mut text: &str, size: usize) -> impl Iterator<Item = &str> {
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
        let (part, rest) = text.split_at(end);
        text = rest;
        Some(part.trim_end())
    })
}

impl Rag {
    pub fn open(path: impl AsRef<Path>, table: &str) -> Result<Self> {
        validate_table(table)?;
        crate::vector::register_vec()?;
        let mut db = Connection::open(path)?;
        let tx = db.transaction()?;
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
        let chunk_size = if hybrid.is_some() {
            chunk_size.min(240)
        } else {
            chunk_size
        };
        let parts: Vec<_> = parts
            .into_iter()
            .map(|(text, meta)| (text, (!meta.is_null()).then(|| meta.to_string())))
            .collect();
        let passages = || {
            parts
                .iter()
                .flat_map(|(text, meta)| chunks(text, chunk_size).map(move |chunk| (chunk, meta)))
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
                    .map(|(text, _)| engine.vector(text))
                    .collect::<Result<Vec<_>>>()
            })
            .transpose()?;
        let t = &self.table;
        let tx = self.db.transaction()?;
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
            for (chunk, metadata) in passages() {
                add.execute(params![id, count, chunk, metadata])?;
                for (term, weight) in terms(chunk) {
                    posting.execute(params![id, count, term, weight])?;
                }
                if let Some((writer, vectors)) = &mut dense {
                    writer.insert(id, count, chunk, &vectors[count])?;
                }
                count += 1;
            }
        }
        tx.commit()?;
        Ok(count)
    }

    pub fn remove(&mut self, id: &str) -> Result<bool> {
        let tx = self.db.transaction()?;
        let removed = delete(&tx, &self.table, id)?;
        tx.commit()?;
        Ok(removed)
    }

    /// Cosine similarity over normalized term frequencies with a bounded context.
    pub fn retrieve(&self, question: &str, options: RetrievalOptions) -> Result<Vec<Passage>> {
        if !(0.0..=1.0).contains(&options.min_similarity) {
            return Err(Error::Invalid("minSimilarity must be between zero and one"));
        }
        let query = terms(question);
        if query.is_empty() || options.limit == 0 || options.max_context_chars == 0 {
            return Ok(vec![]);
        }
        if query.len() > 400 {
            return Err(Error::Invalid("Question exceeds 400 unique terms"));
        }
        let t = &self.table;
        let placeholders = vec!["(?,?)"; query.len()].join(",");
        let mut values = Vec::<rusqlite::types::Value>::new();
        for (term, weight) in query {
            values.push(term.into());
            values.push(weight.into());
        }
        values.push(options.min_similarity.into());
        values.push(
            i64::try_from(options.limit)
                .map_err(|_| Error::Invalid("Invalid limit"))?
                .into(),
        );
        let mut stmt = self.db.prepare(&format!(
            "WITH query(term, weight) AS (VALUES {placeholders})
             SELECT d.doc_id, d.chunk, d.text, d.metadata, SUM(q.weight * p.weight) AS score
             FROM query q JOIN {t}_terms p ON p.term=q.term
             JOIN main.{t} d ON p.doc_id=d.doc_id AND p.chunk=d.chunk
             GROUP BY d.doc_id,d.chunk HAVING score>=?
             ORDER BY score DESC,d.doc_id,d.chunk LIMIT ?"
        ))?;
        let mut rows = stmt.query(params_from_iter(values))?;
        let mut passages = Vec::new();
        let mut left = options.max_context_chars;
        while left > 0 {
            let Some(row) = rows.next()? else {
                break;
            };
            let text: String = row.get(2)?;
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
