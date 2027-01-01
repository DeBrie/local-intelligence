use crate::{
    Answer, Entry, Error, Hybrid, IndexConfig, Rag, Result, RetrievalOptions, SearchOptions,
    VectorStore,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

enum Store {
    Vector(VectorStore),
    Rag(Rag),
}

/// One registry per mobile module. Handles keep SQLite connections alive between
/// async calls, including private :memory: databases. Only calls on the same
/// connection serialize while SQLite is working.
#[derive(Default)]
pub struct Retrieval {
    next: AtomicU64,
    stores: Mutex<HashMap<u64, Arc<Mutex<Store>>>>,
}

impl Retrieval {
    pub fn dispatch_in(
        &self,
        request: &str,
        directory: &str,
    ) -> std::result::Result<String, String> {
        execute(Some(self), request, directory)
            .map(|result| result.to_string())
            .map_err(|err| err.to_string())
    }
}

/// Single-shot SDK and CLI operations keep their original path-based protocol.
pub fn dispatch(request: &str) -> std::result::Result<String, String> {
    execute(None, request, "")
        .map(|result| result.to_string())
        .map_err(|err| err.to_string())
}

fn execute(module: Option<&Retrieval>, request: &str, directory: &str) -> Result<Value> {
    let req: Value = serde_json::from_str(request)?;
    dispatch_with(module, &req, directory, None)
}

/// Dispatch a parsed request with an optional, host-owned local embedding session.
pub fn dispatch_with(
    module: Option<&Retrieval>,
    req: &Value,
    directory: &str,
    hybrid: Option<&mut Hybrid<'_>>,
) -> Result<Value> {
    let review = req.get("reviewSentences");
    if review.is_some()
        && (req["op"] != "rag.retrieve" || hybrid.is_none() || review != Some(&Value::Bool(true)))
    {
        return Err(Error::Invalid("Sentence review requires hybrid retrieval"));
    }
    dispatch_inner(module, req, directory, hybrid, review.is_some())
}

impl crate::StrictQuery {
    /// Retrieve a shortlist without treating a clipped passage as evidence.
    /// The SDK applies finish only after scoring this shortlist.
    pub fn shortlist(
        &self,
        module: Option<&Retrieval>,
        req: &Value,
        directory: &str,
        hybrid: Option<&mut Hybrid<'_>>,
    ) -> Result<Value> {
        if req["op"] != "rag.retrieve" {
            return Err(Error::Invalid("Expected a retrieval shortlist"));
        }
        dispatch_inner(module, req, directory, hybrid, true)
    }
}

fn dispatch_inner(
    module: Option<&Retrieval>,
    req: &Value,
    directory: &str,
    hybrid: Option<&mut Hybrid<'_>>,
    shortlist: bool,
) -> Result<Value> {
    let op = string(req, "op")?;
    let strict = crate::StrictQuery::parse(req)?;
    if req["hybrid"].get("rerankerPath").is_some()
        || req["hybrid"].get("minRerankScore").is_some()
        || req.get("minRerankScore").is_some()
    {
        return Err(Error::Invalid(
            "Neural reranking requires the SDK language feature",
        ));
    }
    if req.get("hybrid").is_some() && hybrid.is_none() {
        return Err(Error::Invalid(
            "Hybrid retrieval requires a local embedding session",
        ));
    }
    if hybrid.is_some() && !matches!(op, "rag.index" | "rag.retrieve" | "rag.answer") {
        return Err(Error::Invalid("Unsupported hybrid operation"));
    }
    let run = |store: &mut Store| {
        let req = strict.as_ref().map_or(req, crate::StrictQuery::request);
        let result = store.execute(op, req, hybrid, shortlist || strict.is_some())?;
        Ok::<_, Error>(match strict {
            Some(filter) => filter.finish(result),
            None => result,
        })
    };
    if let Some(handle) = req.get("handle") {
        if req.get("databasePath").is_some() {
            return Err(Error::Invalid("Specify a handle or databasePath, not both"));
        }
        let id = u64::deserialize(handle)?;
        let mut stores = module
            .ok_or(Error::Invalid("Handles require a mobile session"))?
            .stores
            .lock()
            .map_err(|_| Error::Invalid("Storage unavailable"))?;
        if op == "close" {
            stores.remove(&id);
            return Ok(Value::Null);
        }
        let store = stores
            .get(&id)
            .cloned()
            .ok_or(Error::Invalid("Closed index"))?;
        drop(stores);
        let mut store = store
            .lock()
            .map_err(|_| Error::Invalid("Index unavailable"))?;
        return run(&mut store);
    }

    let directory = Path::new(directory);
    if matches!(op, "rag.backup" | "vector.backup") {
        crate::vector::register_vec()?;
        crate::database::backup(&req["databasePath"], &req["destination"], directory)?;
        return Ok(Value::Null);
    }
    let open = matches!(op, "vector.open" | "rag.open");
    if open && module.is_none() {
        return Err(Error::Invalid("Handles require a mobile session"));
    }
    let database = || crate::database::Database::open(&req["databasePath"], directory, open);
    let mut store = if op.starts_with("vector.") {
        Store::Vector(VectorStore::open_with(
            IndexConfig::deserialize(req)?,
            database,
        )?)
    } else if op.starts_with("rag.") {
        let table = req
            .get("tableName")
            .map(<&str>::deserialize)
            .transpose()?
            .unwrap_or("rag_index");
        Store::Rag(Rag::open_with(table, database)?)
    } else {
        return Err(Error::Invalid("Unknown retrieval operation"));
    };
    if !open {
        return run(&mut store);
    }
    let module = module.ok_or(Error::Invalid("Handles require a mobile session"))?;
    let id = module.next.fetch_add(1, Ordering::Relaxed);
    module
        .stores
        .lock()
        .map_err(|_| Error::Invalid("Storage unavailable"))?
        .insert(id, Arc::new(Mutex::new(store)));
    Ok(json!(id))
}

fn string<'a>(req: &'a Value, key: &str) -> Result<&'a str> {
    req[key]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or(Error::Invalid("Missing required string field"))
}

impl Store {
    fn execute(
        &mut self,
        op: &str,
        req: &Value,
        hybrid: Option<&mut Hybrid<'_>>,
        strict: bool,
    ) -> Result<Value> {
        Ok(match (self, op) {
            (Self::Vector(store), "vector.upsert") => {
                let entries = Vec::<Entry>::deserialize(&req["entries"])?;
                let added =
                    store.upsert(&entries, req["skipDuplicates"].as_bool().unwrap_or(false))?;
                json!({"added":added,"skipped":entries.len()-added})
            }
            (Self::Vector(store), "vector.get") => {
                let Some((entry, created_at)) = store.get_with_timestamp(string(req, "id")?)?
                else {
                    return Ok(Value::Null);
                };
                let mut value = json!(entry);
                if let Some(fields) = value.as_object_mut() {
                    if let Some(created_at) = created_at {
                        fields.insert("createdAt".to_owned(), json!(created_at));
                    }
                    if req["includeEmbedding"] == false {
                        fields.remove("embedding");
                    }
                }
                value
            }
            (Self::Vector(store), "vector.search") => json!(store.search(
                &Vec::<f32>::deserialize(&req["embedding"])?,
                SearchOptions::deserialize(req)?
            )?),
            (Self::Vector(store), "vector.remove") => json!(store.remove(string(req, "id")?)?),
            (Self::Vector(store), "vector.clear") => {
                store.clear()?;
                Value::Null
            }
            (Self::Vector(store), "vector.stats") => json!(store.stats()?),
            (Self::Rag(rag), "rag.index") => {
                let size = req
                    .get("chunkSize")
                    .map(usize::deserialize)
                    .transpose()?
                    .unwrap_or(800);
                let parts = [(string(req, "text")?, req["metadata"].clone())];
                json!({"chunks":rag.index_parts(string(req,"id")?,parts,size,hybrid)?})
            }
            (Self::Rag(rag), "rag.stats") => rag.stats()?,
            (Self::Rag(rag), "rag.clear") => {
                rag.clear()?;
                Value::Null
            }
            (Self::Rag(rag), "rag.remove") => json!(rag.remove(string(req, "id")?)?),
            (Self::Rag(rag), "rag.retrieve" | "rag.answer") => {
                let question = string(req, "question")?;
                let mut options = RetrievalOptions::deserialize(req)?;
                let scope = match req.get("documentIds") {
                    None => None,
                    Some(Value::Array(ids))
                        if ids
                            .iter()
                            .all(|id| id.as_str().is_some_and(|s| !s.trim().is_empty())) =>
                    {
                        Some(serde_json::to_string(ids)?)
                    }
                    _ => {
                        return Err(Error::Invalid(
                            "documentIds must be an array of nonempty strings",
                        ))
                    }
                };
                let sources = if let Some(engine) = hybrid {
                    if req.get("minSimilarity").is_none() {
                        options.min_similarity = 0.45;
                    }
                    rag.retrieve_hybrid_scoped(question, options, engine, strict, scope.as_deref())?
                } else {
                    rag.retrieve_scoped(question, options, strict, scope.as_deref())?
                };
                if op == "rag.answer" {
                    json!(Answer::extracts(sources))
                } else {
                    json!(sources)
                }
            }
            _ => return Err(Error::Invalid("Unknown retrieval operation")),
        })
    }
}
