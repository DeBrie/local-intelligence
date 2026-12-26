//! Offline GGUF chat using the model's embedded chat template and CPU inference.
use super::Error;
use llama_cpp_2::{
    context::params::LlamaContextParams,
    llama_backend::LlamaBackend,
    llama_batch::LlamaBatch,
    model::{params::LlamaModelParams, LlamaChatMessage, LlamaModel},
    sampling::LlamaSampler,
};
use std::{num::NonZeroU32, path::Path, sync::LazyLock};

static ENGINE: LazyLock<Result<LlamaBackend, String>> = LazyLock::new(|| {
    let mut runtime = LlamaBackend::init().map_err(|e| e.to_string())?;
    runtime.void_logs();
    Ok(runtime)
});

fn engine(e: impl std::fmt::Display) -> Error {
    Error::Chat(e.to_string())
}

pub struct Chat {
    model: LlamaModel,
    backend: &'static LlamaBackend,
}

impl Chat {
    pub fn load(path: &Path) -> Result<Self, Error> {
        if !path.is_file() {
            return Err(Error::MissingAsset(path.into()));
        }
        let backend = ENGINE.as_ref().map_err(engine)?;
        let model = LlamaModel::load_from_file(
            backend,
            path,
            &LlamaModelParams::default()
                .with_n_gpu_layers(0)
                .with_devices(&[])
                .map_err(engine)?,
        )
        .map_err(engine)?;
        Ok(Self { model, backend })
    }

    /// The callback receives ordered UTF-8 fragments. Return false to cancel
    /// decoding immediately. Each request gets an independent context.
    pub fn generate(
        &mut self,
        prompt: &str,
        max_tokens: usize,
        mut emit: impl FnMut(&str) -> bool,
    ) -> Result<String, Error> {
        if prompt.trim().is_empty() || prompt.len() > 1_048_576 || !(1..=4096).contains(&max_tokens)
        {
            return Err(Error::Invalid("invalid prompt or generation budget"));
        }
        let template = self.model.chat_template(None).map_err(engine)?;
        let user = LlamaChatMessage::new("user".into(), prompt.into()).map_err(engine)?;
        let formatted = self
            .model
            .apply_chat_template(&template, &[user], true)
            .map_err(engine)?;
        let vocab = self.model.vocab();
        let tokens = vocab.tokenize(formatted.as_bytes(), true, true);
        let capacity = self.model.n_ctx_train().min(8192);
        if tokens.is_empty() || tokens.len() + max_tokens > capacity as usize {
            return Err(Error::Invalid(
                "prompt and generation exceed context window",
            ));
        }
        let params = LlamaContextParams::default()
            .with_n_ctx(NonZeroU32::new((tokens.len() + max_tokens) as u32))
            .with_offload_kqv(false)
            .with_op_offload(false)
            .with_n_batch((tokens.len() as u32).max(32))
            .with_n_threads(4)
            .with_n_threads_batch(4);
        let mut ctx = self
            .model
            .new_context(self.backend, params)
            .map_err(engine)?;
        let mut batch = LlamaBatch::new(tokens.len(), 1);
        batch.add_sequence(&tokens, 0, false).map_err(engine)?;
        let mut sampler = LlamaSampler::greedy();
        let mut decoder = encoding_rs::UTF_8.new_decoder_without_bom_handling();
        let mut result = String::new();
        for step in 0..max_tokens {
            ctx.decode(&mut batch).map_err(engine)?;
            let token = sampler.sample(&ctx, batch.n_tokens() - 1);
            if vocab.is_eog(token) {
                break;
            }
            let bytes = vocab.token_to_piece(token, false, None);
            let mut delta = String::with_capacity(bytes.len() * 3 + 4);
            let (_, consumed, _) = decoder.decode_to_string(&bytes, &mut delta, false);
            if consumed != bytes.len() {
                return Err(Error::Chat("Incomplete token decoding".into()));
            }
            if !delta.is_empty() {
                if !emit(&delta) {
                    return Err(Error::Cancelled);
                }
                result.push_str(&delta);
            }
            batch.clear();
            batch
                .add(token, (tokens.len() + step) as i32, &[0], true)
                .map_err(engine)?;
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires a local chat GGUF via LI_CHAT_MODEL"]
    fn streams_and_cancels() {
        let path = std::env::var("LI_CHAT_MODEL").unwrap();
        let mut model = Chat::load(Path::new(&path)).unwrap();
        let mut full = String::new();
        let prompt = "What is the capital of France?";
        let result = model
            .generate(prompt, 24, |s| {
                full.push_str(s);
                true
            })
            .unwrap();
        println!("{result}");
        assert_eq!(result, full);
        assert!(!result.is_empty());
        assert!(matches!(
            model.generate(prompt, 24, |_| false),
            Err(Error::Cancelled)
        ));
    }
}
