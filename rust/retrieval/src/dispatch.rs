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
    let op = string(req, "op")?;
    if let Some(strict) = crate::StrictQuery::parse(req)? {
        let candidates = dispatch_with(module, strict.request(), directory, hybrid)?;
        return Ok(strict.finish(candidates));
    }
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
    if let Some(handle) = req.get("handle") {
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
        return store.execute(op, req, hybrid);
    }

    let name = string(req, "databasePath")?;
    let open = matches!(op, "vector.open" | "rag.open");
    if open && module.is_none() {
        return Err(Error::Invalid("Handles require a mobile session"));
    }
    let path = if name == ":memory:" {
        if !open {
            return Err(Error::Invalid(
                "Use a persistent databasePath across bridge calls",
            ));
        }
        name.into()
    } else {
        // Path::join preserves an absolute path supplied by the app.
        Path::new(directory).join(name)
    };
    let mut store = if op.starts_with("vector.") {
        Store::Vector(VectorStore::open(path, IndexConfig::deserialize(req)?)?)
    } else if op.starts_with("rag.") {
        let table = req
            .get("tableName")
            .map(<&str>::deserialize)
            .transpose()?
            .unwrap_or("rag_index");
        Store::Rag(Rag::open(path, table)?)
    } else {
        return Err(Error::Invalid("Unknown retrieval operation"));
    };
    if !open {
        return store.execute(op, req, hybrid);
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
    fn execute(&mut self, op: &str, req: &Value, hybrid: Option<&mut Hybrid<'_>>) -> Result<Value> {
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
            (Self::Rag(rag), "rag.remove") => json!(rag.remove(string(req, "id")?)?),
            (Self::Rag(rag), "rag.retrieve" | "rag.answer") => {
                let question = string(req, "question")?;
                let mut options = RetrievalOptions::deserialize(req)?;
                let sources = if let Some(engine) = hybrid {
                    if req.get("minSimilarity").is_none() {
                        options.min_similarity = 0.45;
                    }
                    rag.retrieve_hybrid(question, options, engine)?
                } else {
                    rag.retrieve(question, options)?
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
