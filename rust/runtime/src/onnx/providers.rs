//! ONNX provider policy. Availability means the loaded ORT advertises an EP.
//! Session creation can still fail, and individual operators can run on CPU.
use super::{engine, resolve_threads, Error, Session};
use ort::ep::{self, ExecutionProvider};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Acceleration {
    #[default]
    Cpu,
    Auto,
    CoreML,
    Nnapi,
    Cuda,
    DirectML,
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

fn initialize() -> Result<(), Error> {
    #[cfg(not(target_os = "ios"))]
    {
        let library = std::env::var_os("ORT_DYLIB_PATH").unwrap_or_else(|| {
            format!(
                "{}onnxruntime{}",
                std::env::consts::DLL_PREFIX,
                std::env::consts::DLL_SUFFIX
            )
            .into()
        });
        ort::init_from(library).map_err(engine)?.commit();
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
            Self::Nnapi => advertised(ep::NNAPI::default()),
            Self::Cuda => advertised(ep::CUDA::default()),
            Self::DirectML => advertised(ep::DirectML::default()),
            Self::Auto => false,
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
            Self::Cuda => ep::CUDA::default().build(),
            Self::DirectML => {
                builder = builder.with_memory_pattern(false).map_err(engine)?;
                builder = builder.with_parallel_execution(false).map_err(engine)?;
                ep::DirectML::default().build()
            }
            Self::Cpu => return builder.commit_from_file(model).map_err(engine),
            Self::Auto => unreachable!(),
        };
        builder = builder
            .with_execution_providers([ep.error_on_failure()])
            .map_err(engine)?;
        builder.commit_from_file(model).map_err(engine)
    }
}

/// Candidate order for automatic placement, ending with CPU.
pub fn providers() -> Result<Vec<Acceleration>, Error> {
    use Acceleration::*;
    initialize()?;
    Ok([CoreML, Nnapi, Cuda, DirectML, Cpu]
        .into_iter()
        .filter(|p| p.available())
        .collect())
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
    if options.acceleration == Acceleration::Cpu {
        initialize()?;
        return Acceleration::Cpu
            .open(model, threads, profile)
            .map(|s| (s, Acceleration::Cpu));
    }
    choose(options.acceleration, &providers()?, |p| {
        p.open(model, threads, profile)
    })
}

#[cfg(test)]
mod tests {
    use super::{Acceleration::*, *};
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
