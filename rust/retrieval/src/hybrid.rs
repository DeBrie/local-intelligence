//! Optional BM25 + vector retrieval. The host supplies a local embedder.
//! Ranking happens entirely on the device, with no second model required.
use crate::{rag::terms, Error, Passage, Rag, Result, RetrievalOptions};
use rusqlite::{params, Connection, Statement};
use std::collections::BTreeMap;

/// The fingerprint must cover both the encoder weights and preprocessing.
pub struct Hybrid<'a> {
    pub fingerprint: &'a str,
    pub embed: &'a mut dyn FnMut(&str) -> Result<Vec<f32>>,
    pub rerank: bool,
}

pub(crate) struct Writer<'a> {
    dense: Statement<'a>,
    lexical: Statement<'a>,
    fingerprint: &'a str,
}

impl Writer<'_> {
    pub(crate) fn insert(
        &mut self,
        id: &str,
        chunk: usize,
        text: &str,
        vector: &[u8],
    ) -> Result<()> {
        let rowid = self
            .dense
            .insert(params![id, chunk, self.fingerprint, vector])?;
        self.lexical.execute(params![rowid, text])?;
        Ok(())
    }
}

impl Hybrid<'_> {
    pub(crate) fn vector(&mut self, text: &str) -> Result<Vec<u8>> {
        let values = (self.embed)(text)?;
        if self.fingerprint.is_empty()
            || !(1..=8192).contains(&values.len())
            || !values.iter().all(|v| v.is_finite())
            || !values.iter().any(|&v| v != 0.0)
        {
            return Err(Error::Invalid("Invalid hybrid embedding or model identity"));
        }
        Ok(values.into_iter().flat_map(f32::to_le_bytes).collect())
    }

    pub(crate) fn writer<'a>(
        &'a self,
        db: &'a Connection,
        t: &str,
        width: usize,
    ) -> Result<Writer<'a>> {
        // A contentless FTS index avoids a second copy of the passage. The
        // trigger also covers replacement/deletion from the original sparse API.
        db.execute_batch(&format!(
            "CREATE TABLE IF NOT EXISTS {t}_dense (
                id INTEGER PRIMARY KEY, doc_id TEXT NOT NULL, chunk INTEGER NOT NULL,
                model TEXT NOT NULL, embedding BLOB NOT NULL, UNIQUE(doc_id,chunk)
             );
             CREATE VIRTUAL TABLE IF NOT EXISTS {t}_fts USING fts5(text,content='');
             CREATE TRIGGER IF NOT EXISTS {t}_delete_dense AFTER DELETE ON {t} BEGIN
               INSERT INTO {t}_fts({t}_fts,rowid,text)
                 SELECT 'delete',id,old.text FROM {t}_dense
                 WHERE doc_id=old.doc_id AND chunk=old.chunk;
               DELETE FROM {t}_dense WHERE doc_id=old.doc_id AND chunk=old.chunk;
             END;"
        ))?;
        let incompatible: bool = db.query_row(
            &format!(
                "SELECT EXISTS(SELECT 1 FROM {t}_dense WHERE model<>? OR length(embedding)<>?)"
            ),
            params![self.fingerprint, width],
            |r| r.get(0),
        )?;
        if incompatible {
            return Err(Error::Invalid(
                "Incompatible hybrid model. Rebuild the index.",
            ));
        }
        Ok(Writer {
            dense: db.prepare(&format!(
                "INSERT INTO {t}_dense(doc_id,chunk,model,embedding) VALUES(?,?,?,?)"
            ))?,
            lexical: db.prepare(&format!("INSERT INTO {t}_fts(rowid,text) VALUES(?,?)"))?,
            fingerprint: self.fingerprint,
        })
    }
}

/// Keep lexical-only hits eligible for exact terms while filtering incidental
/// overlaps. The second pass rewards whole-query coverage and dense relevance.
fn score(
    query: &BTreeMap<String, f64>,
    text: &str,
    cosine: f64,
    rrf: f64,
    rerank: bool,
) -> (f64, f64) {
    let words = terms(text);
    let mut matched = 0;
    let mut lexical = 0.;
    for (term, weight) in query {
        if let Some(value) = words.get(term) {
            matched += 1;
            lexical += weight * value;
        }
    }
    let coverage = matched as f64 / query.len() as f64;
    let relevance = cosine.max(lexical * coverage).clamp(0., 1.);
    let rank = if rerank {
        // RRF's maximum for two lists and k=60 is 2/61.
        0.65 * relevance + 0.20 * coverage + 0.15 * (61. / 2.) * rrf
    } else {
        rrf
    };
    (rank, relevance)
}

impl Rag {
    pub fn retrieve_hybrid(
        &self,
        question: &str,
        options: RetrievalOptions,
        engine: &mut Hybrid<'_>,
    ) -> Result<Vec<Passage>> {
        self.retrieve_hybrid_candidates(question, options, engine, false)
    }

    pub(crate) fn retrieve_hybrid_candidates(
        &self,
        question: &str,
        options: RetrievalOptions,
        engine: &mut Hybrid<'_>,
        strict: bool,
    ) -> Result<Vec<Passage>> {
        self.retrieve_hybrid_scoped(question, options, engine, strict, None)
    }

    pub(crate) fn retrieve_hybrid_scoped(
        &self,
        question: &str,
        options: RetrievalOptions,
        engine: &mut Hybrid<'_>,
        strict: bool,
        scope: Option<&str>,
    ) -> Result<Vec<Passage>> {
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
        let tx = self.db.read()?.unchecked_transaction()?;
        let empty: bool =
            tx.query_row(&format!("SELECT NOT EXISTS(SELECT 1 FROM {t})"), [], |r| {
                r.get(0)
            })?;
        if empty {
            return Ok(vec![]);
        }
        let dense: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=? COLLATE NOCASE)",
            [format!("{t}_dense")],
            |r| r.get(0),
        )?;
        let needs_index = Error::Invalid(
            "Missing or incompatible embeddings. Reindex all documents with this hybrid model.",
        );
        if !dense {
            return Err(needs_index);
        }
        let vector = engine.vector(question)?;
        let incompatible: bool = tx.query_row(
            &format!(
                "SELECT EXISTS(SELECT 1 FROM {t} d LEFT JOIN {t}_dense e USING(doc_id,chunk)
               WHERE e.id IS NULL OR e.model<>? OR length(e.embedding)<>?)"
            ),
            params![engine.fingerprint, vector.len()],
            |r| r.get(0),
        )?;
        if incompatible {
            return Err(needs_index);
        }
        // Query terms are alphanumeric, quoted and bound, never FTS operators.
        let expr = query
            .keys()
            .map(|term| format!("\"{term}\""))
            .collect::<Vec<_>>()
            .join(" OR ");
        let depth = i64::try_from(options.limit.saturating_mul(4).max(20))
            .map_err(|_| Error::Invalid("Invalid limit"))?;
        // Rank each bounded pool independently, then fuse the union. Compute
        // cosine again for lexical hits outside the dense pool.
        let edges = crate::rag::edge_columns(t, strict);
        let mut stmt = tx.prepare(&format!(
            "WITH lex AS (
               SELECT rowid AS id, rank FROM {t}_fts WHERE {t}_fts MATCH ?1
               AND (?4 IS NULL OR rowid IN (SELECT id FROM {t}_dense WHERE doc_id IN (SELECT value FROM json_each(?4))))
               ORDER BY rank, rowid LIMIT ?2
             ), sem AS (
               SELECT id, vec_distance_cosine(embedding,?3) AS distance FROM {t}_dense
               WHERE ?4 IS NULL OR doc_id IN (SELECT value FROM json_each(?4))
               ORDER BY distance, id LIMIT ?2
             ), ranks AS (
               SELECT id, row_number() OVER (ORDER BY rank,id) AS pos FROM lex
               UNION ALL
               SELECT id, row_number() OVER (ORDER BY distance,id) FROM sem
             ), fused AS (
               SELECT id, SUM(1.0/(60+pos)) AS rrf FROM ranks GROUP BY id
             )
             SELECT d.doc_id, d.chunk, d.text, d.metadata, 1-vec_distance_cosine(e.embedding,?3), f.rrf {edges}
             FROM fused f JOIN {t}_dense e ON e.id=f.id JOIN main.{t} d USING(doc_id,chunk)"
        ))?;
        let mut rows = stmt.query(params![expr, depth, vector, scope])?;
        let mut candidates = Vec::new();
        while let Some(row) = rows.next()? {
            let text: String = row.get(2)?;
            let (rank, similarity) = score(&query, &text, row.get(4)?, row.get(5)?, engine.rerank);
            if similarity <= 0. || similarity < options.min_similarity {
                continue;
            }
            let text = if strict {
                let whole = crate::rag::complete_statements(&text, row.get(6)?, row.get(7)?);
                if whole.is_empty() {
                    continue;
                }
                whole.to_owned()
            } else {
                text
            };
            let metadata: Option<String> = row.get(3)?;
            candidates.push((
                rank,
                Passage {
                    id: row.get(0)?,
                    chunk: row.get(1)?,
                    text,
                    similarity,
                    metadata: metadata
                        .map(|s| serde_json::from_str(&s))
                        .transpose()?
                        .unwrap_or_default(),
                },
            ));
        }
        candidates.sort_by(|(a, x), (b, y)| {
            b.total_cmp(a)
                .then_with(|| y.similarity.total_cmp(&x.similarity))
                .then_with(|| x.id.cmp(&y.id))
                .then_with(|| x.chunk.cmp(&y.chunk))
        });
        let mut left = options.max_context_chars;
        let mut results = Vec::new();
        for (_, mut source) in candidates.into_iter().take(options.limit) {
            if left == 0 {
                break;
            }
            source.text = source.text.chars().take(left).collect();
            left -= source.text.chars().count();
            results.push(source);
        }
        Ok(results)
    }
}
