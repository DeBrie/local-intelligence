//! Prompt lookup proposes repeated token spans. Only target logits determine output.
use super::{engine, Chat, Error, LlamaBatch, LlamaSampler, LlamaToken};

#[derive(Default, Debug)]
pub struct SpeculativeResult {
    pub text: String,
    pub generated: usize,
    pub proposed: usize,
    pub accepted: usize,
    /// Target decode calls after prefill, including ordinary single-token steps.
    pub rounds: usize,
}

// Prefer a longer suffix, breaking ties in favour of the most recent occurrence.
// Bound search independently of prompt size and never read beyond committed text.
fn lookup(history: &[LlamaToken], limit: usize) -> &[LlamaToken] {
    if limit == 0 {
        return &[];
    }
    let history = &history[history.len().saturating_sub(1024)..];
    for n in (2..=history.len().saturating_sub(1).min(5)).rev() {
        let suffix = &history[history.len() - n..];
        if let Some(i) = history[..history.len() - 1]
            .windows(n)
            .rposition(|w| w == suffix)
        {
            let tail = &history[i + n..];
            return &tail[..tail.len().min(limit)];
        }
    }
    &[]
}

impl Chat {
    /// Greedy prompt lookup with up to eight draft tokens per target call.
    pub fn generate_speculative(
        &mut self,
        prompt: &str,
        max_tokens: usize,
        chat_template: Option<&str>,
        draft_tokens: usize,
        mut emit: impl FnMut(&str) -> bool,
    ) -> Result<SpeculativeResult, Error> {
        if prompt.trim().is_empty() || prompt.len() > 1_048_576 || !(1..=4096).contains(&max_tokens)
        {
            return Err(Error::Invalid("invalid prompt or generation budget"));
        }
        if !(1..=8).contains(&draft_tokens) {
            return Err(Error::Invalid("Expected draftTokens in 1..=8"));
        }
        let mut history = self.prompt_tokens(prompt, max_tokens, chat_template)?;
        let params = self.context_params((history.len() + max_tokens) as u32, history.len() as u32);
        let mut ctx = self
            .model
            .new_context(self.backend, params)
            .map_err(engine)?;
        if let Some((adapter, scale)) = self.adapter.as_mut() {
            ctx.lora_adapter_set(adapter, *scale).map_err(engine)?;
        }
        let vocab = self.model.vocab();
        let mut batch = LlamaBatch::new(history.len().max(1 + draft_tokens), 1);
        batch.add_sequence(&history, 0, false).map_err(engine)?;
        ctx.decode(&mut batch).map_err(engine)?;
        let mut sampler = LlamaSampler::greedy();
        let mut decoder = encoding_rs::UTF_8.new_decoder_without_bom_handling();
        let mut result = SpeculativeResult::default();
        let mut publish = |token, result: &mut SpeculativeResult| -> Result<(), Error> {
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
                result.text.push_str(&delta);
            }
            result.generated += 1;
            Ok(())
        };

        // 'next' is verified by the target but has not entered the KV cache.
        let mut next = sampler.sample(&ctx, -1);
        while result.generated < max_tokens && !vocab.is_eog(next) {
            publish(next, &mut result)?;
            let remaining = max_tokens - result.generated;
            if remaining == 0 {
                break;
            }
            let start = history.len();
            history.push(next);
            let draft = lookup(&history, draft_tokens.min(remaining)).to_vec();
            result.proposed += draft.len();
            batch.clear();
            batch.add(next, start as i32, &[0], true).map_err(engine)?;
            for (i, &token) in draft.iter().enumerate() {
                batch
                    .add(token, (start + i + 1) as i32, &[0], true)
                    .map_err(engine)?;
            }
            ctx.decode(&mut batch).map_err(engine)?;
            result.rounds += 1;
            for i in 0..=draft.len() {
                // Row i predicts the token AFTER the seed and i accepted drafts.
                next = sampler.sample(&ctx, i as i32);
                if vocab.is_eog(next) {
                    return Ok(result);
                }
                if i == draft.len() {
                    break;
                }
                if next != draft[i] {
                    let removed = ctx
                        .clear_kv_cache_seq(Some(0), Some(history.len() as u32), None)
                        .map_err(engine)?;
                    if !removed {
                        return Err(Error::Invalid(
                            "Model cannot roll back speculative KV state",
                        ));
                    }
                    break;
                }
                result.accepted += 1;
                history.push(next);
                publish(next, &mut result)?;
                if result.generated == max_tokens {
                    return Ok(result);
                }
            }
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_prompt_lookup() {
        let ids = [1, 2, 3, 4, 0, 2, 3, 5, 1, 2, 3].map(LlamaToken);
        assert_eq!(lookup(&ids, 2), &ids[3..5]);
        assert!(lookup(&ids, 0).is_empty());
        assert!(lookup(&ids[..3], 8).is_empty());
        assert!(lookup(&[], 8).is_empty());
        let repeats = [1, 1, 1].map(LlamaToken);
        assert_eq!(lookup(&repeats, 8), &repeats[..1]);
    }

    #[test]
    #[ignore = "requires LI_CHAT_MODEL pointing to a local GGUF"]
    fn real_speculative() {
        let path = std::env::var("LI_CHAT_MODEL").unwrap();
        let mut model = Chat::load(std::path::Path::new(&path)).unwrap();
        let prompt =
            "Repeat this exactly: red green blue red green blue red green blue red green blue.";
        let mut proposed = 0;
        for (text, limit) in [
            (prompt, 1),
            (prompt, 9),
            (prompt, 32),
            ("What is the capital of France?", 24),
        ] {
            let expected = model.generate(text, limit, |_| true).unwrap();
            let mut streamed = String::new();
            let got = model
                .generate_speculative(text, limit, None, 4, |part| {
                    streamed.push_str(part);
                    true
                })
                .unwrap();
            eprintln!("{got:?}");
            assert_eq!(got.text, expected);
            assert_eq!(got.text, streamed);
            assert!(got.accepted <= got.proposed && got.accepted <= got.generated);
            assert!(got.generated <= limit);
            proposed += got.proposed;
        }
        assert!(proposed > 0);
        assert!(matches!(
            model.generate_speculative(prompt, 32, None, 0, |_| true),
            Err(Error::Invalid(_))
        ));
        assert!(matches!(
            model.generate_speculative(prompt, 32, None, 4, |_| false),
            Err(Error::Cancelled)
        ));
        assert!(!model
            .generate_speculative(prompt, 8, None, 8, |_| true)
            .unwrap()
            .text
            .is_empty());
    }
}
