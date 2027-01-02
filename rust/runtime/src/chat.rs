//! Offline GGUF chat using the model's embedded chat template and CPU or opt-in GPU inference.
use super::Error;
use llama_cpp_2::{
    context::params::LlamaContextParams,
    llama_backend::LlamaBackend,
    llama_batch::LlamaBatch,
    model::{params::LlamaModelParams, LlamaChatMessage, LlamaChatTemplate, LlamaModel},
    sampling::LlamaSampler,
    token::LlamaToken,
};
use std::{num::NonZeroU32, path::Path, sync::LazyLock};

static ENGINE: LazyLock<Result<LlamaBackend, String>> = LazyLock::new(|| {
    let mut runtime = LlamaBackend::init().map_err(|e| e.to_string())?;
    #[cfg(feature = "vlm")]
    llama_cpp_2::send_logs_to_tracing(llama_cpp_2::LogOptions::default().with_logs_enabled(false));
    runtime.void_logs();
    Ok(runtime)
});

fn engine(e: impl std::fmt::Display) -> Error {
    Error::Chat(e.to_string())
}

// Only expose named, tested llama.cpp formats. Free-form Jinja is not a
// portable request format and can be misidentified as a different template.
fn named_template(name: &str) -> Result<LlamaChatTemplate, Error> {
    match name {
        "chatml" | "llama2" | "llama3" | "gemma" | "phi3" | "mistral-v1" | "mistral-v3"
        | "mistral-v3-tekken" | "mistral-v7" | "mistral-v7-tekken" => {
            LlamaChatTemplate::new(name).map_err(engine)
        }
        _ => Err(Error::Invalid("unsupported GGUF chatTemplate")),
    }
}

/// Choose a token ID from the logits or return None to stop. The text lookup
/// returns no bytes for invalid, end-of-generation and control tokens.
pub type TokenFilter<'a> =
    dyn FnMut(&[f32], &dyn Fn(usize) -> Vec<u8>) -> Result<Option<usize>, Error> + 'a;

/// Enabling the feature makes Metal available without changing CPU-only requests.
pub const METAL_ENABLED: bool = cfg!(all(
    feature = "metal",
    any(
        target_os = "macos",
        all(target_os = "ios", not(target_abi = "sim"))
    )
));

pub const VULKAN_ENABLED: bool = cfg!(all(
    feature = "vulkan",
    target_os = "android",
    target_pointer_width = "64"
));

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Acceleration {
    #[default]
    Cpu,
    Auto,
    Metal,
    Vulkan,
}

struct Gpu {
    provider: &'static str,
    enabled: bool,
    matches: fn(&str) -> bool,
    unavailable: &'static str,
    load_failed: &'static str,
    label: &'static str,
}

const METAL: Gpu = Gpu {
    provider: "metal",
    enabled: METAL_ENABLED,
    matches: |name| matches!(name, "MTL" | "Metal"),
    unavailable: "metal-unavailable",
    load_failed: "metal-load-failed",
    label: "Metal",
};
const VULKAN: Gpu = Gpu {
    provider: "vulkan",
    enabled: VULKAN_ENABLED,
    matches: |name| name == "Vulkan",
    unavailable: "vulkan-unavailable",
    load_failed: "vulkan-load-failed",
    label: "Vulkan",
};

/// Engines recognized by this build and the initialized native runtime.
pub fn available_backends() -> Vec<&'static str> {
    let Ok(engine) = ENGINE.as_ref() else {
        return vec![];
    };
    let mut providers = vec![];
    if engine.supports_gpu_offload() {
        let devices = llama_cpp_2::list_llama_ggml_backend_devices();
        for gpu in [METAL, VULKAN] {
            if gpu.enabled && devices.iter().any(|d| (gpu.matches)(&d.backend)) {
                providers.push(gpu.provider);
            }
        }
    }
    providers.push("cpu");
    providers
}

impl Acceleration {
    fn gpu(self) -> Option<Gpu> {
        match self {
            Self::Cpu => None,
            Self::Auto if cfg!(target_os = "android") => Some(VULKAN),
            Self::Auto | Self::Metal => Some(METAL),
            Self::Vulkan => Some(VULKAN),
        }
    }
}

#[derive(Clone, Copy, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Placement {
    pub provider: &'static str,
    /// Full-offload placement counts the decoder layers plus the output.
    /// Individual operations can still execute on CPU.
    pub offloaded_layers: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fallback_reason: Option<&'static str>,
}

pub struct Chat {
    // Owned and freed by the base model. A different adapter requires a new model.
    adapter: Option<(llama_cpp_2::model::LlamaLoraAdapter, f32)>,
    model: LlamaModel,
    backend: &'static LlamaBackend,
    placement: Placement,
}

impl Chat {
    pub fn load(path: &Path) -> Result<Self, Error> {
        Self::load_with_acceleration(path, Acceleration::Cpu)
    }

    pub fn load_with_acceleration(path: &Path, policy: Acceleration) -> Result<Self, Error> {
        if !path.is_file() {
            return Err(Error::MissingAsset(path.into()));
        }
        let backend = ENGINE.as_ref().map_err(engine)?;
        let mut fallback_reason = None;
        if let Some(gpu) = policy.gpu() {
            let device = if gpu.enabled && backend.supports_gpu_offload() {
                llama_cpp_2::list_llama_ggml_backend_devices()
                    .into_iter()
                    .find(|dev| (gpu.matches)(&dev.backend))
            } else {
                None
            };
            match device {
                Some(dev) => match Self::load_gpu(path, backend, dev.index, gpu.provider) {
                    Ok(chat) => return Ok(chat),
                    Err(err) if policy != Acceleration::Auto => {
                        return Err(engine(format!(
                            "GGUF {} initialization failed: {err}",
                            gpu.label
                        )));
                    }
                    Err(_) => fallback_reason = Some(gpu.load_failed),
                },
                None if policy != Acceleration::Auto => {
                    return Err(engine(format!(
                        "GGUF {} unavailable on this build or device",
                        gpu.label
                    )));
                }
                None => fallback_reason = Some(gpu.unavailable),
            }
        }
        let model = LlamaModel::load_from_file(
            backend,
            path,
            &LlamaModelParams::default()
                .with_n_gpu_layers(0)
                .with_devices(&[])
                .map_err(engine)?,
        )
        .map_err(engine)?;
        Ok(Self {
            adapter: None,
            model,
            backend,
            placement: Placement {
                provider: "cpu",
                offloaded_layers: 0,
                fallback_reason,
            },
        })
    }

    fn load_gpu(
        path: &Path,
        backend: &'static LlamaBackend,
        device: usize,
        provider: &'static str,
    ) -> Result<Self, Error> {
        // Pin a matching GPU device. Never let llama.cpp pick a different GPU
        // or silently turn a strict request into an empty device list.
        let params = LlamaModelParams::default()
            .with_devices(&[device])
            .map_err(engine)?
            .with_n_gpu_layers(u32::MAX);
        let model = LlamaModel::load_from_file(backend, path, &params).map_err(engine)?;
        let placement = Placement {
            provider,
            offloaded_layers: model.n_layer() + 1,
            fallback_reason: None,
        };
        let chat = Self {
            adapter: None,
            model,
            backend,
            placement,
        };
        // Loading weights alone does not initialize all GPU kernels. Verify
        // a real decode before caching the model or emitting any user data.
        {
            let mut ctx = chat
                .model
                .new_context(backend, chat.context_params(32, 32))
                .map_err(engine)?;
            let mut batch = LlamaBatch::new(1, 1);
            batch.add(LlamaToken(0), 0, &[0], true).map_err(engine)?;
            ctx.decode(&mut batch).map_err(engine)?;
        }
        Ok(chat)
    }

    /// Consume a fresh model so an adapter never bleeds into other sessions.
    pub fn with_adapter(mut self, path: &Path, scale: f32) -> Result<Self, Error> {
        if self.adapter.is_some() || !scale.is_finite() || scale.abs() > 16.0 {
            return Err(Error::Invalid(
                "expected one LoRA adapter with scale in [-16,16]",
            ));
        }
        if !path.is_file() {
            return Err(Error::MissingAsset(path.into()));
        }
        self.adapter = Some((self.model.lora_adapter_init(path).map_err(engine)?, scale));
        Ok(self)
    }

    pub fn placement(&self) -> Placement {
        self.placement
    }

    fn context_params(&self, capacity: u32, batch: u32) -> LlamaContextParams {
        let gpu = self.placement.offloaded_layers > 0;
        LlamaContextParams::default()
            .with_n_ctx(NonZeroU32::new(capacity))
            .with_offload_kqv(gpu)
            .with_op_offload(gpu)
            .with_n_batch(batch.max(32))
            .with_n_threads(4)
            .with_n_threads_batch(4)
    }

    /// The callback receives ordered UTF-8 fragments. Return false to cancel
    /// decoding immediately. Each request gets an independent context.
    pub fn generate(
        &mut self,
        prompt: &str,
        max_tokens: usize,
        emit: impl FnMut(&str) -> bool,
    ) -> Result<String, Error> {
        self.generate_with_template(prompt, max_tokens, None, emit)
    }

    /// Override a missing or incompatible embedded format for this call only.
    pub fn generate_with_template(
        &mut self,
        prompt: &str,
        max_tokens: usize,
        chat_template: Option<&str>,
        emit: impl FnMut(&str) -> bool,
    ) -> Result<String, Error> {
        self.generate_filtered(prompt, max_tokens, chat_template, None, emit)
    }

    /// The filter, when supplied, takes the place of greedy sampling.
    pub fn generate_filtered(
        &mut self,
        prompt: &str,
        max_tokens: usize,
        chat_template: Option<&str>,
        filter: Option<&mut TokenFilter<'_>>,
        emit: impl FnMut(&str) -> bool,
    ) -> Result<String, Error> {
        self.generate_counted(prompt, max_tokens, chat_template, filter, emit)
            .map(|(text, _)| text)
    }

    /// Return the response and sampled token count, excluding EOG. A UTF-8
    /// fragment can span multiple tokens, so counting callbacks is incorrect.
    pub fn generate_counted(
        &mut self,
        prompt: &str,
        max_tokens: usize,
        chat_template: Option<&str>,
        filter: Option<&mut TokenFilter<'_>>,
        emit: impl FnMut(&str) -> bool,
    ) -> Result<(String, usize), Error> {
        self.generate_observed(prompt, max_tokens, chat_template, filter, emit, || {})
    }

    /// Observe each sampled token before UTF-8 conversion, excluding EOG.
    /// The observer and text listener run synchronously on the calling thread.
    pub fn generate_observed(
        &mut self,
        prompt: &str,
        max_tokens: usize,
        chat_template: Option<&str>,
        filter: Option<&mut TokenFilter<'_>>,
        emit: impl FnMut(&str) -> bool,
        sampled: impl FnMut(),
    ) -> Result<(String, usize), Error> {
        if prompt.trim().is_empty() || prompt.len() > 1_048_576 || !(1..=4096).contains(&max_tokens)
        {
            return Err(Error::Invalid("invalid prompt or generation budget"));
        }
        let template = match chat_template {
            Some(name) => named_template(name)?,
            None => self.model.chat_template(None).map_err(|_| {
                Error::Invalid("GGUF has no readable chat template. Supply chatTemplate")
            })?,
        };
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
        let params = self.context_params((tokens.len() + max_tokens) as u32, tokens.len() as u32);
        let mut ctx = self
            .model
            .new_context(self.backend, params)
            .map_err(engine)?;
        if let Some((adapter, scale)) = self.adapter.as_mut() {
            ctx.lora_adapter_set(adapter, *scale).map_err(engine)?;
        }
        let mut batch = LlamaBatch::new(tokens.len(), 1);
        batch.add_sequence(&tokens, 0, false).map_err(engine)?;
        ctx.decode(&mut batch).map_err(engine)?;
        self.decode(ctx, tokens.len() as i32, max_tokens, filter, emit, sampled)
    }

    /// Describe one RGB frame using a matching local llama.cpp vision projector.
    #[cfg(feature = "vlm")]
    pub fn describe(
        &mut self,
        projector: &Path,
        frame: (u32, u32, &[u8]),
        prompt: &str,
        max_tokens: usize,
        emit: impl FnMut(&str) -> bool,
    ) -> Result<String, Error> {
        use llama_cpp_2::mtmd::{
            mtmd_default_marker, MtmdBitmap, MtmdContext, MtmdContextParams, MtmdInputText,
        };
        let marker = mtmd_default_marker();
        let (width, height, bytes) = frame;
        if prompt.trim().is_empty()
            || prompt.len() > 65536
            || prompt.contains(marker)
            || !(1..=4096).contains(&max_tokens)
            || width == 0
            || height == 0
            || u64::from(width) * u64::from(height) > 24_000_000
            || bytes.len() != width as usize * height as usize * 3
        {
            return Err(Error::Invalid("invalid frame, prompt or generation budget"));
        }
        let path = projector
            .to_str()
            .filter(|_| projector.is_file())
            .ok_or_else(|| Error::MissingAsset(projector.into()))?;
        let mut encoder = MtmdContext::init_from_file(
            path,
            &self.model,
            &MtmdContextParams {
                use_gpu: self.placement.offloaded_layers > 0,
                print_timings: false,
                n_threads: 4,
                ..Default::default()
            },
        )
        .map_err(engine)?;
        if !encoder.support_vision() {
            return Err(Error::Invalid("projector lacks vision support"));
        }
        let template = self.model.chat_template(None).map_err(engine)?;
        let user =
            LlamaChatMessage::new("user".into(), format!("{marker}\n{prompt}")).map_err(engine)?;
        let text = self
            .model
            .apply_chat_template(&template, &[user], true)
            .map_err(engine)?;
        let bitmap = MtmdBitmap::from_image_data(width, height, bytes).map_err(engine)?;
        let input = MtmdInputText {
            text,
            add_special: true,
            parse_special: true,
        };
        let chunks = encoder.tokenize(input, &[&bitmap]).map_err(engine)?;
        let capacity = self.model.n_ctx_train().min(8192);
        if chunks.is_empty() || chunks.total_tokens() + max_tokens > capacity as usize {
            return Err(Error::Invalid("image and prompt exceed context window"));
        }
        let params = self.context_params(capacity, 512);
        let mut ctx = self
            .model
            .new_context(self.backend, params)
            .map_err(engine)?;
        if let Some((adapter, scale)) = self.adapter.as_mut() {
            ctx.lora_adapter_set(adapter, *scale).map_err(engine)?;
        }
        let position = chunks
            .eval_chunks(&mut encoder, &mut ctx, 0, 0, 512, true)
            .map_err(engine)?;
        if position <= 0 || position as usize + max_tokens > capacity as usize {
            return Err(Error::Invalid("projected image exceeds context window"));
        }
        self.decode(ctx, position, max_tokens, None, emit, || {})
            .map(|(text, _)| text)
    }

    /// Both prefill paths leave the final input logits ready for sampling.
    fn decode(
        &self,
        mut ctx: llama_cpp_2::context::LlamaContext<'_>,
        position: i32,
        max_tokens: usize,
        mut filter: Option<&mut TokenFilter<'_>>,
        mut emit: impl FnMut(&str) -> bool,
        mut sampled: impl FnMut(),
    ) -> Result<(String, usize), Error> {
        let vocab = self.model.vocab();
        let mut batch = LlamaBatch::new(1, 1);
        let mut sampler = LlamaSampler::greedy();
        let mut decoder = encoding_rs::UTF_8.new_decoder_without_bom_handling();
        let mut result = String::new();
        let mut generated = 0;
        for step in 0..max_tokens {
            let token = if let Some(select) = filter.as_deref_mut() {
                let logits = ctx.get_logits();
                let piece = |id: usize| {
                    if id >= logits.len() {
                        return Vec::new();
                    }
                    let token = LlamaToken(id as i32);
                    if vocab.is_eog(token) || vocab.is_control(token) {
                        return Vec::new();
                    }
                    vocab.token_to_piece(token, false, None)
                };
                let Some(id) = select(logits, &piece)? else {
                    break;
                };
                if id >= logits.len() {
                    return Err(Error::Invalid(
                        "token filter returned an out-of-range token",
                    ));
                }
                LlamaToken(id as i32)
            } else {
                sampler.sample(&ctx, -1)
            };
            if vocab.is_eog(token) {
                break;
            }
            sampled();
            generated += 1;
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
            if step + 1 < max_tokens {
                batch.clear();
                batch
                    .add(token, position + step as i32, &[0], true)
                    .map_err(engine)?;
                ctx.decode(&mut batch).map_err(engine)?;
            }
        }
        Ok((result, generated))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gpu_policies_reject_other_backends() {
        assert!(Acceleration::Cpu.gpu().is_none());
        let metal = Acceleration::Metal.gpu().unwrap();
        let vulkan = Acceleration::Vulkan.gpu().unwrap();
        assert!((metal.matches)("MTL"));
        assert!((vulkan.matches)("Vulkan"));
        assert!(!(metal.matches)("Vulkan"));
        assert!(!(vulkan.matches)("CPU"));
        assert!(!(vulkan.matches)("MTL"));
        let auto = Acceleration::Auto.gpu().unwrap();
        let android = cfg!(target_os = "android");
        assert_eq!(auto.provider, if android { "vulkan" } else { "metal" });
        assert!(!vulkan.enabled || android);
    }

    #[test]
    fn restricts_template_overrides_to_builtin_names() {
        for name in ["chatml", "gemma", "llama2", "llama3", "phi3", "mistral-v3"] {
            assert_eq!(named_template(name).unwrap().to_str().unwrap(), name);
        }
        for name in ["", "other", "<|im_start|>", "chatml\0"] {
            assert!(named_template(name).is_err());
        }
    }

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
        let mut count = 0;
        let (filtered, generated) = model
            .generate_counted(
                prompt,
                8,
                Some("chatml"),
                Some(&mut |logits, piece| {
                    assert!(piece(logits.len()).is_empty());
                    count += 1;
                    if count > 1 {
                        return Ok(None);
                    }
                    Ok((0..logits.len()).find(|&id| piece(id) == b"{"))
                }),
                |_| true,
            )
            .unwrap();
        assert_eq!(filtered, "{");
        assert_eq!(generated, 1);
        assert_eq!(count, 2);
        assert!(matches!(
            model.generate_filtered(
                prompt,
                8,
                None,
                Some(&mut |logits, _| Ok(Some(logits.len()))),
                |_| true
            ),
            Err(Error::Invalid(_))
        ));
        assert!(matches!(
            model.generate(prompt, 24, |_| false),
            Err(Error::Cancelled)
        ));
    }
}
