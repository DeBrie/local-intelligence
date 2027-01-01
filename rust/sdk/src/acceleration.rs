//! Opt-in graph diagnostics. Use fixed synthetic inputs, no document or prompt
//! data. Profiling runs in a separate session so tracing cannot bias timings.
use super::{
    error, models,
    runtime::onnx::{self, Acceleration, SessionOptions},
    session_options, SdkError,
};
use ort::{session::Session, value::Tensor};
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::Path, time::Instant};

type Result<T> = std::result::Result<T, SdkError>;
enum Input {
    Image(Tensor<f32>),
    Text(Tensor<i64>, Tensor<i64>, Tensor<i64>),
}

impl Input {
    fn new(workload: &str) -> Result<Self> {
        match workload {
            "vision.classify" => {
                let pixels = (0..3 * 224 * 224)
                    .map(|i| (i % 251) as f32 / 64. - 2.)
                    .collect::<Vec<_>>();
                Ok(Self::Image(
                    Tensor::from_array(([1usize, 3, 224, 224], pixels)).map_err(error)?,
                ))
            }
            "embed" => {
                let row = |v: Vec<i64>| Tensor::from_array(([1usize, 16], v)).map_err(error);
                Ok(Self::Text(
                    row((101..117).collect())?,
                    row(vec![1; 16])?,
                    row(vec![0; 16])?,
                ))
            }
            _ => Err(error("Expected workload embed or vision.classify")),
        }
    }

    fn run(&self, session: &mut Session) -> Result<Vec<f32>> {
        let (outputs, expected): (_, &[i64]) = match self {
            Self::Image(pixels) => (
                session.run(ort::inputs![pixels]).map_err(error)?,
                &[1, 1000],
            ),
            Self::Text(ids, mask, types) => (
                session
                    .run(ort::inputs![
                        "input_ids" => ids, "attention_mask" => mask, "token_type_ids" => types
                    ])
                    .map_err(error)?,
                &[1, 16, 384],
            ),
        };
        let output = match self {
            Self::Image(_) => (outputs.len() == 1).then(|| &outputs[0]),
            Self::Text(..) => outputs.get("last_hidden_state"),
        }
        .ok_or_else(|| error("Expected benchmark graph output"))?;
        let (shape, scores) = output.try_extract_tensor::<f32>().map_err(error)?;
        if &shape[..] != expected || !scores.iter().all(|v| v.is_finite()) {
            return Err(error(
                "Unexpected benchmark output shape or non-finite result",
            ));
        }
        Ok(scores.to_vec())
    }
}

fn cosine(candidate: &[f32], reference: &[f32]) -> Result<f64> {
    let dot = |x: &[f32], y: &[f32]| {
        x.iter()
            .zip(y)
            .map(|(&a, &b)| f64::from(a) * f64::from(b))
            .sum::<f64>()
    };
    let norm = (dot(candidate, candidate) * dot(reference, reference)).sqrt();
    if norm == 0. || candidate.len() != reference.len() {
        return Err(error("Invalid benchmark reference"));
    }
    Ok((dot(candidate, reference) / norm).clamp(-1., 1.))
}

fn kernels(trace: &Value) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    if let Some(events) = trace.as_array() {
        for event in events {
            if event["cat"] == "Node" {
                if let Some(name) = event["args"]["provider"].as_str() {
                    *counts.entry(name.to_owned()).or_default() += 1;
                }
            }
        }
    }
    counts
}

fn profile(
    graph: &Path,
    input: &Input,
    options: SessionOptions,
    scratch: &Path,
) -> Result<BTreeMap<String, usize>> {
    let tmp = tempfile::tempdir_in(scratch).map_err(error)?;
    let (mut session, _) =
        onnx::open_with_profile(graph, options, Some(&tmp.path().join("trace"))).map_err(error)?;
    input.run(&mut session)?;
    let path = session.end_profiling().map_err(error)?;
    drop(session);
    let path = Path::new(&path);
    if path.parent() != Some(tmp.path()) || path.metadata().map_err(error)?.len() > 16 * 1024 * 1024
    {
        return Err(error("Unexpected ONNX profile path or size"));
    }
    let trace = std::fs::read(path).map_err(error)?;
    Ok(kernels(&serde_json::from_slice(&trace).map_err(error)?))
}

struct Timing {
    load_ms: f64,
    median_ms: f64,
    output: Vec<f32>,
}
fn measure(graph: &Path, input: &Input, options: SessionOptions) -> Result<Timing> {
    let start = Instant::now();
    let (mut session, _) = onnx::open_session(graph, options).map_err(error)?;
    let load_ms = start.elapsed().as_secs_f64() * 1000.;
    let output = input.run(&mut session)?;
    let mut samples = [0.; 5];
    for sample in &mut samples {
        let start = Instant::now();
        let _ = input.run(&mut session)?;
        *sample = start.elapsed().as_secs_f64() * 1000.;
    }
    samples.sort_by(f64::total_cmp);
    Ok(Timing {
        load_ms,
        median_ms: samples[2],
        output,
    })
}

fn eligible(
    provider: Acceleration,
    counts: &BTreeMap<String, usize>,
    score: f64,
    ms: f64,
    cpu_ms: f64,
) -> bool {
    use ort::ep::{self, ExecutionProvider};
    let expected = match provider {
        Acceleration::CoreML => ep::CoreML::default().name(),
        Acceleration::Nnapi => ep::NNAPI::default().name(),
        Acceleration::Cuda => ep::CUDA::default().name(),
        Acceleration::DirectML => ep::DirectML::default().name(),
        Acceleration::Qnn => ep::QNN::default().name(),
        _ => return false,
    };
    score >= 0.999 && ms > 0. && ms < cpu_ms * 0.95 && counts.get(expected).is_some_and(|&n| n > 0)
}

struct Winners {
    overall: (Acceleration, f64),
    automatic: (Acceleration, f64),
}

impl Winners {
    fn new(cpu_ms: f64) -> Self {
        Self {
            overall: (Acceleration::Cpu, cpu_ms),
            automatic: (Acceleration::Cpu, cpu_ms),
        }
    }

    fn consider(&mut self, provider: Acceleration, ms: f64) {
        if ms < self.overall.1 {
            self.overall = (provider, ms);
        }
        // QNN always requires explicit provisioning, even if it is fastest.
        if provider != Acceleration::Qnn && ms < self.automatic.1 {
            self.automatic = (provider, ms);
        }
    }
}

pub(super) fn benchmark(request: &Value) -> Result<Value> {
    let field = |key: &str| {
        request[key]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| error(format!("Expected {key}")))
    };
    let workload = field("workload")?;
    let graph = Path::new(field("modelPath")?);
    let scratch = Path::new(field("scratchPath")?)
        .canonicalize()
        .map_err(error)?;
    if !scratch.is_dir() {
        return Err(error("scratchPath must be a writable directory"));
    }
    let _guard = models::inference_guard(workload)?;
    let input = Input::new(workload)?;
    let mut options = session_options(request)?;
    let providers = onnx::providers().map_err(error)?;
    // Surface unwritable app directories instead of presenting them as CPU-only hardware.
    tempfile::tempdir_in(&scratch)
        .map_err(error)?
        .close()
        .map_err(error)?;
    options.acceleration = Acceleration::Cpu;
    let cpu = measure(graph, &input, options)?;
    let mut winners = Winners::new(cpu.median_ms);
    let mut results = Vec::new();
    for provider in std::iter::once(Acceleration::Cpu)
        .chain(providers.into_iter().filter(|p| *p != Acceleration::Cpu))
    {
        options.acceleration = provider;
        let timing;
        let sample = if provider == Acceleration::Cpu {
            &cpu
        } else {
            match measure(graph, &input, options) {
                Ok(value) => {
                    timing = value;
                    &timing
                }
                Err(_) => {
                    results.push(json!({"provider":provider,"status":"failed"}));
                    continue;
                }
            }
        };
        let score = match cosine(&sample.output, &cpu.output) {
            Ok(value) => value,
            Err(_) if provider != Acceleration::Cpu => {
                results.push(json!({"provider":provider,"status":"failed"}));
                continue;
            }
            Err(err) => return Err(err),
        };
        let counts = profile(graph, &input, options, &scratch).unwrap_or_default();
        if eligible(provider, &counts, score, sample.median_ms, cpu.median_ms) {
            winners.consider(provider, sample.median_ms);
        }
        results.push(
            json!({"provider":provider,"status":"ok","loadMs":sample.load_ms,
            "medianMs":sample.median_ms,"cosine":score,"kernels":counts}),
        );
    }
    onnx::remember_measurement(graph, options.threads, winners.automatic.0);
    Ok(
        json!({"recommended":winners.overall.0,"recommendedAuto":winners.automatic.0,"results":results}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires local MiniLM, MobileNet and ONNX Runtime with profiling"]
    fn profiles_both_graphs_without_leaving_traces() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/parity");
        let tmp = tempfile::tempdir().unwrap();
        for (workload, graph) in [
            ("embed", "language/minilm/model_quantized.onnx"),
            ("vision.classify", "vision/mobilenet.onnx"),
        ] {
            let report = benchmark(&json!({"workload": workload, "modelPath":base.join(graph),
                "scratchPath":tmp.path()}))
            .unwrap();
            let session = onnx::open_session(
                &base.join(graph),
                SessionOptions {
                    acceleration: Acceleration::Auto,
                    threads: None,
                },
            )
            .unwrap();
            assert_eq!(json!(session.1), report["recommendedAuto"]);
            assert_ne!(report["recommendedAuto"], "qnn");
            let cpu = &report["results"][0];
            assert_eq!(cpu["provider"], "cpu");
            assert!(cpu["kernels"]["CPUExecutionProvider"].as_u64().unwrap() > 0);
            assert!(cpu["medianMs"].as_f64().unwrap() > 0.);
            assert!(tmp.path().read_dir().unwrap().next().is_none());
        }
    }

    #[test]
    fn qnn_win_keeps_the_best_automatic_candidate_in_either_order() {
        use Acceleration::*;
        let mut winners = Winners::new(10.);
        winners.consider(Qnn, 2.);
        assert_eq!(winners.overall.0, Qnn);
        assert_eq!(winners.automatic.0, Cpu);
        for entries in [[(Nnapi, 5.), (Qnn, 2.)], [(Qnn, 2.), (Nnapi, 5.)]] {
            let mut winners = Winners::new(10.);
            for (provider, ms) in entries {
                winners.consider(provider, ms);
            }
            assert_eq!(winners.overall.0, Qnn);
            assert_eq!(winners.automatic.0, Nnapi);
        }
    }

    #[test]
    fn recommends_only_faster_accurate_accelerated_runs() {
        let mut counts = kernels(&json!([
            {"cat":"Session","args":{"provider":"CUDAExecutionProvider"}},
            {"cat":"Node","args":{"provider":"CPUExecutionProvider"}},
            {"cat":"Node","args":{}}
        ]));
        assert!(!eligible(Acceleration::CoreML, &counts, 1., 1., 2.));
        counts.insert("CoreMLExecutionProvider".into(), 1);
        assert!(eligible(Acceleration::CoreML, &counts, 1., 1., 2.));
        assert!(!eligible(Acceleration::CoreML, &counts, 0.98, 1., 2.));
        assert!(!eligible(Acceleration::CoreML, &counts, 1., 1.98, 2.));
        assert!(!eligible(Acceleration::Nnapi, &counts, 1., 1., 2.));
        counts.insert("NnapiExecutionProvider".into(), 1);
        assert!(eligible(Acceleration::Nnapi, &counts, 1., 1., 2.));
        assert!(cosine(&[0.], &[0.]).is_err());
    }
}
