//! Shared runtime. The default build has no inference or database dependency.
use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};

#[cfg(feature = "chat")]
pub mod chat;
#[cfg(feature = "onnx")]
pub mod onnx;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[cfg(feature = "chat")]
    #[error("llama.cpp: {0}")]
    Chat(String),
    #[error("Generation cancelled")]
    Cancelled,
    #[error("Invalid model ID or revision")]
    InvalidKey,
    #[error("Missing model asset: {0}")]
    MissingAsset(PathBuf),
    #[error("Invalid model input or output: {0}")]
    Invalid(&'static str),
    #[error("Inference session busy")]
    Busy,
    #[error("Inference session unavailable")]
    Unavailable,
    #[cfg(feature = "onnx")]
    #[error("{0}")]
    Tokenizer(#[from] local_intelligence_tokenizer::TokenizerError),
    #[cfg(feature = "onnx")]
    #[error("ONNX Runtime: {0}")]
    Engine(String),
}

/// Resolves the model/revision layout used by the benchmark cache.
/// Never download a replacement or mix weights from another revision.
pub fn model_directory(root: &Path, id: &str, revision: &str) -> Result<PathBuf, Error> {
    for s in [id, revision] {
        if s.is_empty()
            || s.starts_with('.')
            || !s
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
        {
            return Err(Error::InvalidKey);
        }
    }
    Ok(root.join(id).join(revision))
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub platform: &'static str,
    pub architecture: &'static str,
    pub cpu_threads: usize,
    pub simd: bool,
}

pub fn device() -> Device {
    Device {
        platform: std::env::consts::OS,
        architecture: std::env::consts::ARCH,
        cpu_threads: std::thread::available_parallelism().map_or(1, usize::from),
        simd: cfg!(any(
            target_feature = "neon",
            target_feature = "sse2",
            target_feature = "simd128"
        )),
    }
}

struct CachedSession<S, Options> {
    directory: PathBuf,
    options: Options,
    session: S,
    last_access: Instant,
}

/// Only one model is resident per cache. Changing model, revision or session
/// options releases the previous session before loading the next one.
pub struct SessionCache<S, Options = ()>(Mutex<Option<CachedSession<S, Options>>>);
impl<S, Options> Default for SessionCache<S, Options> {
    fn default() -> Self {
        Self(Mutex::new(None))
    }
}

impl<S> SessionCache<S> {
    pub fn run<T>(
        &self,
        directory: &Path,
        load: impl FnOnce(&Path) -> Result<S, Error>,
        infer: impl FnOnce(&mut S) -> Result<T, Error>,
    ) -> Result<T, Error> {
        self.run_with_options(directory, (), |path, ()| load(path), infer)
    }
}

impl<S, Options: Clone + Eq> SessionCache<S, Options> {
    pub fn run_with_options<T>(
        &self,
        directory: &Path,
        options: Options,
        load: impl FnOnce(&Path, Options) -> Result<S, Error>,
        infer: impl FnOnce(&mut S) -> Result<T, Error>,
    ) -> Result<T, Error> {
        // Generation callbacks can reenter the host. A busy session must
        // reject overlapping work instead of waiting for its own callback.
        let mut current = self.0.try_lock().map_err(|e| match e {
            std::sync::TryLockError::WouldBlock => Error::Busy,
            std::sync::TryLockError::Poisoned(_) => Error::Unavailable,
        })?;
        if current
            .as_ref()
            .is_none_or(|cached| cached.directory != directory || cached.options != options)
        {
            *current = None;
            *current = Some(CachedSession {
                directory: directory.into(),
                options: options.clone(),
                session: load(directory, options)?,
                last_access: Instant::now(),
            });
        }
        let cached = current.as_mut().ok_or(Error::Unavailable)?;
        let result = infer(&mut cached.session);
        cached.last_access = Instant::now();
        result
    }

    /// Inspect or evict one directory without disturbing a different cached model.
    pub fn session_at(&self, directory: &Path, unload: bool) -> Result<bool, Error> {
        let mut current = self.0.try_lock().map_err(|e| match e {
            std::sync::TryLockError::WouldBlock => Error::Busy,
            std::sync::TryLockError::Poisoned(_) => Error::Unavailable,
        })?;
        let loaded = current
            .as_ref()
            .is_some_and(|entry| entry.directory == directory);
        if loaded && unload {
            *current = None;
        }
        Ok(loaded)
    }

    /// Safe for a host memory warning. Never interrupt an active operation.
    pub fn unload_if_idle(&self, minimum: Duration) -> bool {
        let Ok(mut current) = self.0.try_lock() else {
            return false;
        };
        if current
            .as_ref()
            .is_some_and(|cached| cached.last_access.elapsed() >= minimum)
        {
            *current = None;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restricts_model_paths() {
        for name in ["..", "", "/tmp", "a/b", "c:\\x"] {
            assert!(model_directory(Path::new("root"), name, "v1").is_err());
            assert!(model_directory(Path::new("root"), "bert", name).is_err());
        }
        assert_eq!(
            model_directory(Path::new("root"), "bert", "1.2").unwrap(),
            Path::new("root/bert/1.2")
        );
    }
    #[test]
    fn targeted_unload_only_releases_the_requested_idle_model() {
        let cache = SessionCache::default();
        let model = Path::new("model/v1");
        cache
            .run(
                model,
                |_| Ok(()),
                |_| {
                    assert!(matches!(cache.session_at(model, true), Err(Error::Busy)));
                    Ok(())
                },
            )
            .unwrap();
        assert!(!cache.session_at(Path::new("model/v2"), true).unwrap());
        assert!(cache.session_at(model, false).unwrap());
        assert!(cache.session_at(model, true).unwrap());
        assert!(!cache.session_at(model, false).unwrap());
    }

    #[test]
    fn cache_tracks_session_options_at_the_same_path() {
        let cache = SessionCache::default();
        let mut loads = 0;
        for threads in [None, Some(1), Some(1), Some(2), None] {
            let actual = cache
                .run_with_options(
                    Path::new("model/v1"),
                    threads,
                    |_, count| {
                        loads += 1;
                        Ok(count)
                    },
                    |count| Ok(*count),
                )
                .unwrap();
            assert_eq!(actual, threads);
        }
        assert_eq!(loads, 4);
    }
    #[test]
    fn cache_tracks_revision_and_never_evicts_busy_sessions() {
        let cache = SessionCache::default();
        let a = Path::new("model/v1");
        cache
            .run(
                a,
                |_| Ok(1),
                |_| {
                    assert!(!cache.unload_if_idle(Duration::ZERO));
                    assert!(matches!(
                        cache.run(a, |_| panic!(), |_| Ok(())),
                        Err(Error::Busy)
                    ));
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(cache.run(a, |_| panic!(), |x| Ok(*x)).unwrap(), 1);
        assert!(!cache.unload_if_idle(Duration::from_secs(60)));
        assert_eq!(
            cache
                .run(Path::new("model/v2"), |_| Ok(2), |x| Ok(*x))
                .unwrap(),
            2
        );
        assert!(cache.unload_if_idle(Duration::ZERO));
        assert!(cache
            .run(a, |_| Err(Error::Unavailable), |_| Ok(()))
            .is_err());
        assert_eq!(cache.run(a, |_| Ok(3), |x| Ok(*x)).unwrap(), 3);
    }
}
