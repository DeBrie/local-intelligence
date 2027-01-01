//! One process per engine. The benchmark CLI owns the workload and verifies reports.
use llama_cpp_2::{
    context::params::LlamaContextParams,
    llama_backend::LlamaBackend,
    llama_batch::LlamaBatch,
    model::{params::LlamaModelParams, LlamaChatMessage, LlamaModel},
    sampling::LlamaSampler,
};
use local_intelligence::chat::Chat;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{error::Error, num::NonZeroU32, path::PathBuf, time::Instant};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Request {
    engine: String,
    model_path: PathBuf,
    prompt: String,
    max_tokens: usize,
    repetitions: usize,
}

// Mirror Chat's one-turn CPU settings without calling its generation path.
fn direct(
    backend: &LlamaBackend,
    model: &LlamaModel,
    request: &Request,
    mut sampled: impl FnMut(),
) -> Result<(String, usize)> {
    let template = model.chat_template(None)?;
    let user = LlamaChatMessage::new("user".into(), request.prompt.clone())?;
    let prompt = model.apply_chat_template(&template, &[user], true)?;
    let vocab = model.vocab();
    let input = vocab.tokenize(prompt.as_bytes(), true, true);
    let capacity = input.len() + request.max_tokens;
    if input.is_empty() || capacity > model.n_ctx_train().min(8192) as usize {
        return Err("invalid context length".into());
    }
    let params = LlamaContextParams::default()
        .with_n_ctx(NonZeroU32::new(capacity as u32))
        .with_n_threads(4)
        .with_n_threads_batch(4)
        .with_n_batch(input.len().max(32) as u32)
        .with_offload_kqv(false)
        .with_op_offload(false);
    let mut ctx = model.new_context(backend, params)?;
    let mut batch = LlamaBatch::new(input.len(), 1);
    batch.add_sequence(&input, 0, false)?;
    ctx.decode(&mut batch)?;
    let mut sampler = LlamaSampler::greedy();
    let mut decoder = encoding_rs::UTF_8.new_decoder_without_bom_handling();
    let mut output = String::new();
    let mut generated = 0;
    for step in 0..request.max_tokens {
        let token = sampler.sample(&ctx, -1);
        if vocab.is_eog(token) {
            break;
        }
        sampled();
        generated += 1;
        let bytes = vocab.token_to_piece(token, false, None);
        let mut delta = String::with_capacity(bytes.len() * 3 + 4);
        let (_, consumed, _) = decoder.decode_to_string(&bytes, &mut delta, false);
        if consumed != bytes.len() {
            return Err("incomplete UTF-8 decoding".into());
        }
        if !delta.is_empty() {
            output.push_str(&delta);
        }
        if generated < request.max_tokens {
            batch.clear();
            batch.add(token, (input.len() + step) as i32, &[0], true)?;
            ctx.decode(&mut batch)?;
        }
    }
    Ok((output, generated))
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn peak_bytes() -> Option<u64> {
    let mut usage = std::mem::MaybeUninit::uninit();
    // SAFETY: getrusage initialises a valid rusage on success.
    let rss = unsafe {
        if libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()) != 0 {
            return None;
        }
        usage.assume_init().ru_maxrss
    };
    (rss > 0).then(|| rss as u64 * if cfg!(target_os = "linux") { 1024 } else { 1 })
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn peak_bytes() -> Option<u64> {
    None
}

fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

fn main() -> Result<()> {
    let request: Request = serde_json::from_reader(std::io::stdin().lock())?;
    if !(1..=1000).contains(&request.repetitions) || !(1..=4096).contains(&request.max_tokens) {
        return Err("invalid workload".into());
    }
    let start = Instant::now();
    let mut chat = None;
    let mut raw = None;
    match request.engine.as_str() {
        "local" => chat = Some(Chat::load(&request.model_path)?),
        "llama.cpp" => {
            let mut backend = LlamaBackend::init()?;
            backend.void_logs();
            let params = LlamaModelParams::default()
                .with_n_gpu_layers(0)
                .with_devices(&[])?;
            let model = LlamaModel::load_from_file(&backend, &request.model_path, &params)?;
            raw = Some((model, backend));
        }
        _ => return Err("unknown engine".into()),
    }
    let load_ms = ms(start);
    let mut rows = vec![];
    for _ in 0..=request.repetitions {
        let start = Instant::now();
        let mut first = None;
        let mut last = 0.0;
        let sampled = || {
            last = ms(start);
            first.get_or_insert(last);
        };
        let (text, tokens) = match &mut chat {
            Some(chat) => chat.generate_observed(
                &request.prompt,
                request.max_tokens,
                None,
                None,
                |_| true,
                sampled,
            )?,
            None => {
                let (model, backend) = raw.as_ref().unwrap();
                direct(backend, model, &request, sampled)?
            }
        };
        let elapsed = ms(start);
        if text.trim().is_empty() {
            return Err("empty output".into());
        }
        rows.push(
            json!({"firstMs":first,"lastMs":last,"elapsedMs":elapsed,"tokens":tokens,
            "outputSha256":format!("{:x}",Sha256::digest(text.as_bytes()))}),
        );
    }
    println!(
        "{}",
        json!({"engine":request.engine,"timing":"sampled","loadMs":load_ms,"peakRssBytes":peak_bytes(),
        "provider":"cpu","threads":4,"template":"embedded","temperature":0,"cache":"fresh-context",
        "rows":rows})
    );
    Ok(())
}
