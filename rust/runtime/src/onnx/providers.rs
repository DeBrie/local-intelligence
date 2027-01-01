//! ONNX provider policy. Availability means the loaded ORT advertises an EP.
//! Session creation can still fail, and individual operators can run on CPU.
use super::{engine, resolve_threads, Error, Session};
use ort::ep::{self, ExecutionProvider};
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::Mutex,
    time::SystemTime,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Acceleration {
    #[default]
    Cpu,
    /// Prefer a graph measurement, otherwise try advertised providers in order.
    Auto,
    /// Reuse this process's measured provider for this graph, otherwise CPU.
    Measured,
    CoreML,
    Nnapi,
    Cuda,
    DirectML,
    /// Explicit Qualcomm HTP execution. Do not silently delegate nodes to CPU.
    Qnn,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SessionOptions {
    pub threads: Option<u32>,
    pub acceleration: Acceleration,
}

impl From<Option<u32>> for SessionOptions {
    fn from(threads: Option<u32>) -> Self {
        Self {
            threads,
            ..Self::default()
        }
    }
}

// ort rc.12 constructs errors using the ORT API while holding its loader
// lock. A missing library would re-enter that lock and hang the application.
#[cfg(not(target_os = "ios"))]
fn load_runtime(path: &Path) -> Result<(), Error> {
    let adjacent = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(path)));
    let path = adjacent.as_deref().filter(|p| p.exists()).unwrap_or(path);
    // SAFETY: As in ort::init_from, the host supplies a trusted ONNX Runtime
    // library. Keep its handle alive through initialization of ort's handle.
    unsafe {
        let lib = libloading::Library::new(path).map_err(|e| {
            engine(format!(
                "Cannot load {}. Set ORT_DYLIB_PATH: {e}",
                path.display()
            ))
        })?;
        let base = lib
            .get::<unsafe extern "system" fn() -> *const ort::sys::OrtApiBase>(b"OrtGetApiBase")
            .map_err(engine)?();
        if base.is_null() || ((*base).GetApi)(ort::sys::ORT_API_VERSION).is_null() {
            return Err(engine("ONNX Runtime must support API 20"));
        }
        ort::init_from(path).map_err(engine)?.commit();
    }
    Ok(())
}

fn initialize() -> Result<(), Error> {
    #[cfg(not(target_os = "ios"))]
    {
        static INITIALIZED: std::sync::OnceLock<()> = std::sync::OnceLock::new();
        if INITIALIZED.get().is_some() {
            return Ok(());
        }
        let library = std::env::var_os("ORT_DYLIB_PATH").unwrap_or_else(|| {
            format!(
                "{}onnxruntime{}",
                std::env::consts::DLL_PREFIX,
                std::env::consts::DLL_SUFFIX
            )
            .into()
        });
        load_runtime(Path::new(&library))?;
        let _ = INITIALIZED.set(());
    }
    Ok(())
}

// ORT 1.20 ships CoreML through the dedicated C API only. Later releases
// also support generic EP registration. Both accept the original entry point.
#[cfg(any(target_os = "macos", target_os = "ios"))]
fn append_coreml(builder: &mut ort::session::builder::SessionBuilder) -> Result<(), Error> {
    use ort::{sys as ort_sys, AsPointer};
    use ort_sys::{OrtSessionOptions, OrtStatusPtr};
    #[cfg(target_os = "ios")]
    unsafe extern "C" {
        #[link_name = "OrtSessionOptionsAppendExecutionProvider_CoreML"]
        fn append(options: *mut OrtSessionOptions, flags: u32) -> OrtStatusPtr;
    }
    // SAFETY: iOS links the bundled static ORT. On macOS only pass the
    // session options to the exact ORT instance used by the ort crate.
    unsafe {
        #[cfg(target_os = "macos")]
        let lib = libloading::Library::new(
            std::env::var_os("ORT_DYLIB_PATH").unwrap_or_else(|| "libonnxruntime.dylib".into()),
        )
        .map_err(engine)?;
        #[cfg(target_os = "macos")]
        let append = {
            let base = lib
                .get::<unsafe extern "C" fn() -> *const ort_sys::OrtApiBase>(b"OrtGetApiBase")
                .map_err(engine)?();
            if base.is_null()
                || !std::ptr::eq(((*base).GetApi)(ort_sys::ORT_API_VERSION), ort::api())
            {
                return Err(Error::Engine("CoreML runtime mismatch".into()));
            }
            lib.get::<unsafe extern "C" fn(*mut OrtSessionOptions, u32) -> OrtStatusPtr>(
                b"OrtSessionOptionsAppendExecutionProvider_CoreML",
            )
            .map_err(engine)?
        };
        ort::Error::result_from_status(append(builder.ptr_mut(), 0)).map_err(engine)
    }
}

impl Acceleration {
    fn available(self) -> bool {
        fn advertised(provider: impl ExecutionProvider) -> bool {
            provider.supported_by_platform() && provider.is_available().unwrap_or(false)
        }
        match self {
            Self::Cpu => true,
            Self::CoreML => advertised(ep::CoreML::default()),
            Self::Qnn => advertised(ep::QNN::default()),
            Self::Nnapi => advertised(ep::NNAPI::default()),
            Self::Cuda => advertised(ep::CUDA::default()),
            Self::DirectML => advertised(ep::DirectML::default()),
            Self::Auto | Self::Measured => false,
        }
    }

    fn open(
        self,
        model: &Path,
        threads: Option<usize>,
        profile: Option<&Path>,
    ) -> Result<Session, Error> {
        let mut builder = Session::builder().map_err(engine)?;
        if let Some(prefix) = profile {
            builder = builder.with_profiling(prefix).map_err(engine)?;
        }
        if let Some(count) = threads {
            builder = builder.with_intra_threads(count).map_err(engine)?;
        }
        let ep = match self {
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            Self::CoreML => {
                append_coreml(&mut builder)?;
                return builder.commit_from_file(model).map_err(engine);
            }
            #[cfg(not(any(target_os = "macos", target_os = "ios")))]
            Self::CoreML => return Err(Error::Unavailable),
            // Leave unsupported operations to ORT instead of emulating them in NNAPI.
            Self::Nnapi => ep::NNAPI::default().with_disable_cpu(true).build(),
            Self::Qnn => {
                builder = builder.with_disable_cpu_fallback().map_err(engine)?;
                let backend = if cfg!(target_os = "windows") {
                    "QnnHtp.dll"
                } else {
                    "libQnnHtp.so"
                };
                ep::QNN::default()
                    .with_backend_path(backend)
                    .with_offload_graph_io_quantization(false)
                    .build()
            }
            Self::Cuda => ep::CUDA::default().build(),
            Self::DirectML => {
                builder = builder.with_memory_pattern(false).map_err(engine)?;
                builder = builder.with_parallel_execution(false).map_err(engine)?;
                ep::DirectML::default().build()
            }
            Self::Cpu => return builder.commit_from_file(model).map_err(engine),
            Self::Auto | Self::Measured => unreachable!(),
        };
        builder = builder
            .with_execution_providers([ep.error_on_failure()])
            .map_err(engine)?;
        builder.commit_from_file(model).map_err(engine)
    }
}

// A measurement is local to this process (one ORT instance) and graph.
#[derive(PartialEq, Eq)]
struct Graph {
    path: PathBuf,
    modified: SystemTime,
    bytes: u64,
    threads: Option<u32>,
}

impl Graph {
    fn new(model: &Path, threads: Option<u32>) -> Option<Self> {
        let path = model.canonicalize().ok()?;
        let meta = path.metadata().ok()?;
        Some(Self {
            path,
            modified: meta.modified().ok()?,
            bytes: meta.len(),
            threads,
        })
    }
}

static MEASUREMENTS: Mutex<VecDeque<(Graph, Acceleration)>> = Mutex::new(VecDeque::new());

/// Remember the benchmark's eligible provider for new Auto and Measured sessions.
/// Qualcomm HTP requires explicit vendor provisioning even after profiling.
pub fn remember_measurement(model: &Path, threads: Option<u32>, provider: Acceleration) {
    let Some(graph) = Graph::new(model, threads) else {
        return;
    };
    let Ok(mut cache) = MEASUREMENTS.lock() else {
        return;
    };
    cache.retain(|(entry, _)| entry.path != graph.path || entry.threads != threads);
    if !matches!(
        provider,
        Acceleration::Auto | Acceleration::Measured | Acceleration::Qnn
    ) {
        cache.push_front((graph, provider));
        cache.truncate(16);
    }
}

fn measured(model: &Path, threads: Option<u32>) -> Option<Acceleration> {
    let graph = Graph::new(model, threads)?;
    MEASUREMENTS
        .lock()
        .ok()?
        .iter()
        .find(|(entry, _)| entry == &graph)
        .map(|(_, provider)| *provider)
}

fn provider_order() -> [Acceleration; 6] {
    use Acceleration::*;
    [CoreML, Nnapi, Cuda, DirectML, Qnn, Cpu]
}

/// Advertised providers, including explicit-only QNN.
pub fn providers() -> Result<Vec<Acceleration>, Error> {
    initialize()?;
    Ok(provider_order()
        .into_iter()
        .filter(|p| p.available())
        .collect())
}

fn select<T>(
    model: &Path,
    options: SessionOptions,
    available: impl Fn(Acceleration) -> bool,
    open: impl FnMut(Acceleration) -> Result<T, Error>,
) -> Result<(T, Acceleration), Error> {
    use Acceleration::*;
    let policy = options.acceleration;
    if matches!(policy, Auto | Measured) {
        let winner = measured(model, options.threads);
        // A missing entry permits Auto's heuristic. A CPU win or a vanished
        // accelerator must go straight to CPU, without trying slower providers.
        if winner.is_some() || policy == Measured {
            return match winner {
                Some(p) if p != Cpu && available(p) => choose(Auto, &[p, Cpu], open),
                _ => choose(Cpu, &[Cpu], open),
            };
        }
    }
    let candidates: Vec<_> = provider_order()
        .into_iter()
        .filter(|&p| available(p))
        .collect();
    choose(policy, &candidates, open)
}

fn choose<T>(
    policy: Acceleration,
    candidates: &[Acceleration],
    mut open: impl FnMut(Acceleration) -> Result<T, Error>,
) -> Result<(T, Acceleration), Error> {
    if policy != Acceleration::Auto {
        if !candidates.contains(&policy) {
            return Err(Error::Engine(format!(
                "Requested provider {policy:?} unavailable"
            )));
        }
        return open(policy).map(|t| (t, policy));
    }
    for &provider in candidates {
        // Vendor libraries and QDQ graphs must be deliberately provisioned.
        if provider == Acceleration::Qnn {
            continue;
        }
        match open(provider) {
            Ok(session) => return Ok((session, provider)),
            Err(e) if provider == Acceleration::Cpu => return Err(e),
            Err(_) => continue,
        }
    }
    Err(Error::Unavailable)
}

/// Open an actual graph, returning the provider registered on its ORT session.
pub fn open(model: &Path, options: SessionOptions) -> Result<(Session, Acceleration), Error> {
    open_with_profile(model, options, None)
}

/// Use an app-private temporary prefix for explicit diagnostics only.
pub fn open_with_profile(
    model: &Path,
    options: SessionOptions,
    profile: Option<&Path>,
) -> Result<(Session, Acceleration), Error> {
    let threads = resolve_threads(options.threads)?;
    initialize()?;
    if options.acceleration == Acceleration::Cpu {
        return Acceleration::Cpu
            .open(model, threads, profile)
            .map(|s| (s, Acceleration::Cpu));
    }
    select(model, options, Acceleration::available, |p| {
        p.open(model, threads, profile)
    })
}

#[cfg(test)]
mod tests {
    use super::{Acceleration::*, *};
    #[test]
    #[cfg(not(target_os = "ios"))]
    fn missing_runtime_reports_a_configuration_error() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("missing-runtime");
        let error = load_runtime(&path).unwrap_err().to_string();
        assert!(error.contains("ORT_DYLIB_PATH"), "{error}");
    }
    #[test]
    fn measurements_are_scoped_and_exclude_explicit_only_providers() {
        let graph = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        remember_measurement(&graph, Some(2), Cuda);
        assert_eq!(measured(&graph, Some(2)), Some(Cuda));
        assert_eq!(measured(&graph, None), None);
        assert_eq!(measured(&graph.with_extension("other"), Some(2)), None);
        remember_measurement(&graph, Some(2), Qnn);
        assert_eq!(measured(&graph, Some(2)), None);
        remember_measurement(&graph, Some(2), DirectML);
        remember_measurement(&graph, Some(2), Cpu);
        assert_eq!(measured(&graph, Some(2)), Some(Cpu));
        for provider in [Auto, Measured, Qnn] {
            remember_measurement(&graph, Some(2), provider);
            assert_eq!(measured(&graph, Some(2)), None);
        }
    }

    #[test]
    fn auto_uses_heuristics_only_before_calibration() {
        let graph = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lib.rs");
        let run = |acceleration, threads, absent, failing| {
            let mut tried = Vec::new();
            let (_, provider) = select(
                &graph,
                SessionOptions {
                    acceleration,
                    threads,
                },
                |p| Some(p) != absent,
                |p| {
                    tried.push(p);
                    if Some(p) == failing {
                        Err(Error::Unavailable)
                    } else {
                        Ok(())
                    }
                },
            )
            .unwrap();
            assert_eq!(tried.last(), Some(&provider));
            tried
        };
        let threads = Some(3);
        assert_eq!(run(Auto, threads, None, None), [CoreML]);
        assert_eq!(run(Measured, threads, None, None), [Cpu]);
        remember_measurement(&graph, threads, Cuda);
        assert_eq!(run(Auto, Some(1), None, None), [CoreML]);
        assert_eq!(run(Measured, Some(1), None, None), [Cpu]);
        assert_eq!(run(Nnapi, threads, None, None), [Nnapi]);
        for policy in [Auto, Measured] {
            assert_eq!(run(policy, threads, None, None), [Cuda]);
            assert_eq!(run(policy, threads, Some(Cuda), None), [Cpu]);
            assert_eq!(run(policy, threads, None, Some(Cuda)), [Cuda, Cpu]);
        }
        remember_measurement(&graph, threads, Cpu);
        for policy in [Auto, Measured] {
            assert_eq!(run(policy, threads, None, None), [Cpu]);
        }
    }

    #[test]
    fn qnn_requires_an_explicit_policy_and_never_falls_back() {
        assert!(choose(Qnn, &[Cpu], |_| Ok(())).is_err());
        assert!(choose(Qnn, &[Qnn, Cpu], |p| {
            assert_eq!(p, Qnn);
            Err::<(), _>(Error::Unavailable)
        })
        .is_err());
        assert_eq!(choose(Auto, &[Qnn, Cpu], |_| Ok(())).unwrap().1, Cpu);
    }
    #[test]
    fn auto_falls_through_but_explicit_selection_is_strict() {
        let mut tried = vec![];
        let (_, selected) = choose(Auto, &[Cuda, DirectML, Cpu], |p| {
            tried.push(p);
            if p == Cuda {
                Err(Error::Unavailable)
            } else {
                Ok(())
            }
        })
        .unwrap();
        assert_eq!(tried, [Cuda, DirectML]);
        assert_eq!(selected, DirectML);
        assert!(choose(Cuda, &[Cpu], |_| Ok(())).is_err());
        assert!(choose(Cuda, &[Cuda, Cpu], |p| if p == Cuda {
            Err(Error::Unavailable)
        } else {
            Ok(())
        })
        .is_err());
        assert_eq!(
            choose(Auto, &[Nnapi, Cpu], |p| if p == Cpu {
                Ok(())
            } else {
                Err(Error::Unavailable)
            })
            .unwrap()
            .1,
            Cpu
        );
        assert!(choose(Auto, &[Cpu], |_| Err::<(), _>(Error::Invalid("bad graph"))).is_err());
    }
}
