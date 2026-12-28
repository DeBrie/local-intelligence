use crate::{validate_table, Error, Result};
use rusqlite::{auto_extension, params, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexConfig {
    #[serde(default = "default_table")]
    pub table_name: String,
    pub embedding_dimensions: usize,
    pub model_id: String,
    #[serde(default = "default_revision")]
    pub revision: String,
    #[serde(default = "default_preprocessing")]
    pub preprocessing: String,
}

fn default_table() -> String {
    "vector_index".to_owned()
}
fn default_revision() -> String {
    "unversioned".to_owned()
}
fn default_preprocessing() -> String {
    "default".to_owned()
}

impl IndexConfig {
    pub fn new(model_id: impl Into<String>, embedding_dimensions: usize) -> Self {
        Self {
            table_name: default_table(),
            model_id: model_id.into(),
            embedding_dimensions,
            revision: default_revision(),
            preprocessing: default_preprocessing(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub embedding: Vec<f32>,
    #[serde(default)]
    pub text: String,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub metadata: Value,
}

#[derive(Debug, Serialize)]
pub struct SearchResult {
    pub id: String,
    pub text: String,
    pub similarity: f64,
    #[serde(skip_serializing_if = "Value::is_null")]
    pub metadata: Value,
}

#[derive(Debug, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SearchOptions {
    pub limit: usize,
    pub min_similarity: f64,
    pub include_metadata: bool,
}
impl Default for SearchOptions {
    fn default() -> Self {
        Self {
            limit: 10,
            min_similarity: 0.0,
            include_metadata: true,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub total_entries: usize,
    pub database_size_bytes: u64,
    pub table_name: String,
    pub embedding_dimensions: usize,
}

/// Uses the document and vec0 table layout of React Native's SemanticIndex.
pub struct VectorStore {
    db: crate::database::Database,
    config: IndexConfig,
    cosine: bool,
}

pub(crate) fn register_vec() -> Result<()> {
    // SAFETY: sqlite-vec exposes the SQLite extension entrypoint as an untyped
    // C function. Its actual signature is RawAutoExtension. Registration is
    // idempotent and only affects connections to our bundled SQLite.
    unsafe {
        auto_extension::register_auto_extension(std::mem::transmute::<
            *const (),
            auto_extension::RawAutoExtension,
        >(
            sqlite_vec::sqlite3_vec_init as *const ()
        ))?;
    }
    Ok(())
}

impl VectorStore {
    pub fn open(path: impl AsRef<Path>, config: IndexConfig) -> Result<Self> {
        Self::open_with(config, || crate::database::Database::plain(path))
    }

    pub(crate) fn open_with(
        config: IndexConfig,
        open: impl FnOnce() -> Result<crate::database::Database>,
    ) -> Result<Self> {
        let t = &config.table_name;
        validate_table(t)?;
        let dim = config.embedding_dimensions;
        if !(1..=8192).contains(&dim)
            || config.model_id.trim().is_empty()
            || config.revision.trim().is_empty()
            || config.preprocessing.trim().is_empty()
        {
            return Err(Error::Invalid(
                "Expected a model identity and 1–8192 dimensions",
            ));
        }
        register_vec()?;
        let mut db = open()?;
        let version = db.schema_version()?;
        let tx = db
            .write()?
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let had_vec_table: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name=? COLLATE NOCASE)",
            [format!("{t}_vec")],
            |row| row.get(0),
        )?;
        tx.execute_batch(&format!(
            "CREATE TABLE IF NOT EXISTS {t} (
                rowid INTEGER PRIMARY KEY AUTOINCREMENT, doc_id TEXT UNIQUE NOT NULL,
                text TEXT NOT NULL, embedding TEXT NOT NULL, metadata TEXT,
                created_at INTEGER DEFAULT (strftime('%s','now'))
             );
             CREATE VIRTUAL TABLE IF NOT EXISTS {t}_vec USING vec0(
                embedding float[{dim}] distance_metric=cosine
             );
             CREATE TABLE IF NOT EXISTS li_vector_indexes (
                table_name TEXT PRIMARY KEY COLLATE NOCASE, model_id TEXT NOT NULL,
                revision TEXT NOT NULL, preprocessing TEXT NOT NULL,
                dimensions INTEGER NOT NULL, distance_metric TEXT NOT NULL
             );"
        ))?;
        let schema: String = tx.query_row(
            "SELECT sql FROM sqlite_master WHERE name=? COLLATE NOCASE",
            [format!("{t}_vec")],
            |row| row.get(0),
        )?;
        let schema = schema
            .to_ascii_lowercase()
            .split_whitespace()
            .collect::<String>();
        if !schema.contains(&format!("float[{dim}]")) {
            return Err(Error::Invalid(
                "Incompatible embedding dimensions. Rebuild the index.",
            ));
        }
        // Legacy indexes lack a model identity. Adopt them on first compatible
        // open without modifying any stored vectors or changing the vec0 metric.
        let key = params![
            t,
            config.model_id,
            config.revision,
            config.preprocessing,
            dim
        ];
        tx.execute(
            "INSERT OR IGNORE INTO li_vector_indexes VALUES (?,?,?,?,?,'cosine')",
            key,
        )?;
        let matches: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM li_vector_indexes WHERE table_name=?
                AND model_id=? AND revision=? AND preprocessing=? AND dimensions=? AND distance_metric='cosine')",
            key, |r| r.get(0))?;
        if !matches {
            return Err(Error::Invalid(
                "Incompatible embedding model. Rebuild the index.",
            ));
        }
        // An index first created in a plain SQLite React Native build contains
        // full document vectors. Populate vec0 once when acceleration is enabled.
        if !had_vec_table {
            tx.execute(
                &format!("INSERT INTO {t}_vec(rowid,embedding) SELECT rowid,embedding FROM {t}"),
                [],
            )?;
        }
        tx.commit()?;
        db.save_schema_changes(version)?;
        Ok(Self {
            db,
            config,
            cosine: schema.contains("distance_metric=cosine"),
        })
    }

    fn vector(dim: usize, values: &[f32]) -> Result<String> {
        let norm: f32 = values.iter().map(|x| x * x).sum();
        if dim != values.len() || !norm.is_finite() || norm <= 0.0 {
            return Err(Error::Invalid(
                "Expected a nonzero finite vector of the configured width",
            ));
        }
        Ok(serde_json::to_string(values)?)
    }

    /// Replacements keep the document rowid and update both tables atomically.
    pub fn upsert(&mut self, entries: &[Entry], skip_duplicates: bool) -> Result<usize> {
        let t = &self.config.table_name;
        let tx = self
            .db
            .write()?
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut count = 0;
        for entry in entries {
            if entry.id.is_empty() {
                return Err(Error::Invalid("Missing document id"));
            }
            let old: Option<i64> = tx
                .query_row(
                    &format!("SELECT rowid FROM {t} WHERE doc_id=?"),
                    [&entry.id],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(rowid) = old {
                if skip_duplicates {
                    continue;
                }
                tx.execute(&format!("DELETE FROM {t}_vec WHERE rowid=?"), [rowid])?;
            }
            let vector = Self::vector(self.config.embedding_dimensions, &entry.embedding)?;
            let metadata = (!entry.metadata.is_null()).then(|| entry.metadata.to_string());
            let rowid: i64 = tx.query_row(
                &format!("INSERT INTO {t}(doc_id,text,embedding,metadata) VALUES(?,?,?,?)
                  ON CONFLICT(doc_id) DO UPDATE SET text=excluded.text,embedding=excluded.embedding,metadata=excluded.metadata
                  RETURNING rowid"), params![entry.id, entry.text, vector, metadata], |r| r.get(0)
            )?;
            tx.execute(
                &format!("INSERT INTO {t}_vec(rowid,embedding) VALUES(?,?)"),
                params![rowid, vector],
            )?;
            count += 1;
        }
        tx.commit()?;
        self.db.save()?;
        Ok(count)
    }

    pub fn search(&self, query: &[f32], options: SearchOptions) -> Result<Vec<SearchResult>> {
        let t = &self.config.table_name;
        let vector = Self::vector(self.config.embedding_dimensions, query)?;
        if !(-1.0..=1.0).contains(&options.min_similarity) {
            return Err(Error::Invalid("Invalid minimum similarity"));
        }
        if options.limit == 0 {
            return Ok(Vec::new());
        }
        let nearest = if self.cosine && options.limit <= 4096 {
            format!("SELECT rowid,distance FROM {t}_vec WHERE embedding MATCH ? AND k=? ORDER BY distance")
        } else {
            // Legacy vec0 tables are ordered by L2. Re-score their stored embeddings.
            format!("SELECT rowid,vec_distance_cosine(embedding,?) AS distance FROM {t} ORDER BY distance LIMIT ?")
        };
        let mut stmt = self.db.read()?.prepare(&format!(
            "SELECT d.doc_id,d.text,d.metadata,n.distance FROM ({nearest}) n
             JOIN {t} d ON d.rowid=n.rowid ORDER BY n.distance,d.doc_id"
        ))?;
        let mut rows = stmt.query(params![vector, options.limit])?;
        let mut results = Vec::new();
        while let Some(row) = rows.next()? {
            let Some(distance) = row.get::<_, Option<f64>>(3)? else {
                continue;
            };
            let similarity = (1.0 - distance).clamp(-1., 1.);
            if similarity < options.min_similarity {
                continue;
            }
            results.push(SearchResult {
                id: row.get(0)?,
                text: row.get(1)?,
                similarity,
                metadata: if options.include_metadata {
                    read_json(row, 2)?
                } else {
                    Value::Null
                },
            });
        }
        Ok(results)
    }

    pub fn get(&self, id: &str) -> Result<Option<Entry>> {
        Ok(self.get_with_timestamp(id)?.map(|(entry, _)| entry))
    }

    pub(crate) fn get_with_timestamp(&self, id: &str) -> Result<Option<(Entry, Option<i64>)>> {
        let t = &self.config.table_name;
        let mut stmt = self.db.read()?.prepare(&format!(
            "SELECT text,embedding,metadata,created_at FROM {t} WHERE doc_id=?"
        ))?;
        let mut rows = stmt.query([id])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        Ok(Some((
            Entry {
                id: id.into(),
                text: row.get(0)?,
                embedding: serde_json::from_str(&row.get::<_, String>(1)?)?,
                metadata: read_json(row, 2)?,
            },
            row.get(3)?,
        )))
    }

    pub fn remove(&mut self, id: &str) -> Result<bool> {
        let t = &self.config.table_name;
        let tx = self.db.write()?.transaction()?;
        tx.execute(
            &format!("DELETE FROM {t}_vec WHERE rowid=(SELECT rowid FROM {t} WHERE doc_id=?)"),
            [id],
        )?;
        let removed = tx.execute(&format!("DELETE FROM {t} WHERE doc_id=?"), [id])?;
        tx.commit()?;
        self.db.save()?;
        Ok(removed > 0)
    }

    pub fn clear(&mut self) -> Result<()> {
        let t = &self.config.table_name;
        let tx = self.db.write()?.transaction()?;
        tx.execute_batch(&format!("DELETE FROM {t}_vec; DELETE FROM {t};"))?;
        tx.commit()?;
        self.db.save()?;
        Ok(())
    }

    pub fn stats(&self) -> Result<Stats> {
        let t = &self.config.table_name;
        Ok(Stats {
            table_name: t.clone(),
            embedding_dimensions: self.config.embedding_dimensions,
            total_entries: self.db.read()?.query_row(
                &format!("SELECT COUNT(*) FROM {t}"),
                [],
                |r| r.get(0),
            )?,
            database_size_bytes: self.db.read()?.query_row(
                "SELECT page_size*page_count FROM pragma_page_size, pragma_page_count",
                [],
                |r| r.get(0),
            )?,
        })
    }
}

fn read_json(row: &rusqlite::Row, i: usize) -> Result<Value> {
    let raw = row.get::<_, Option<String>>(i)?;
    Ok(raw
        .map(|s| serde_json::from_str(&s))
        .transpose()?
        .unwrap_or(Value::Null))
}
