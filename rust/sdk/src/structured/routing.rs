//! Optional semantic tool selection. The generator can only supply the
//! chosen tool's arguments, never substitute another tool or force a call.
use super::{decode, error, object, Result};
use crate::{
    language::{MiniLm, EMBEDDINGS},
    session_options,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::Path;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Routing<'a> {
    model_path: &'a str,
    #[serde(default = "similarity")]
    min_similarity: f64,
    #[serde(default = "margin")]
    min_margin: f64,
}

fn similarity() -> f64 {
    0.45
}

fn margin() -> f64 {
    0.05
}

impl Routing<'_> {
    fn select(&self, scores: impl Iterator<Item = f64>) -> Option<usize> {
        let mut winner = None;
        let mut best = f64::NEG_INFINITY;
        let mut second = f64::NEG_INFINITY;
        for (index, score) in scores.enumerate() {
            if !score.is_finite() {
                return None;
            }
            if score > best {
                second = best;
                best = score;
                winner = Some(index);
            } else {
                second = second.max(score);
            }
        }
        winner.filter(|_| {
            best >= self.min_similarity && best > second && best - second >= self.min_margin
        })
    }
}

pub(super) fn route(v: &Value, prompt: &str, config: &Value) -> Result<Value> {
    let config =
        Routing::deserialize(config).map_err(|e| error(format!("Invalid toolRouting: {e}")))?;
    if config.model_path.trim().is_empty()
        || !(0.0..=1.0).contains(&config.min_similarity)
        || !(0.0..=1.0).contains(&config.min_margin)
    {
        return Err(error(
            "Expected toolRouting.modelPath and thresholds in [0,1]",
        ));
    }
    if prompt.len() > 16384 {
        return Err(error("Routing prompt exceeds 16384 bytes"));
    }
    let tools = v["tools"]
        .as_array()
        .ok_or_else(|| error("Expected tools"))?;
    let descriptions = tools
        .iter()
        .map(|tool| {
            tool["description"]
                .as_str()
                .filter(|s| !s.trim().is_empty() && s.len() <= 16384)
                .ok_or_else(|| {
                    error("toolRouting requires non-empty descriptions up to 16384 bytes")
                })
        })
        .collect::<Result<Vec<_>>>()?;
    let options = session_options(v)?;
    let path = Path::new(config.model_path).canonicalize().map_err(error)?;
    let selected = EMBEDDINGS
        .run_with_options(&path, options, MiniLm::load, |model| {
            let query = model.embed(prompt)?;
            if model
                .tool_descriptions
                .iter()
                .map(|(s, _)| s.as_str())
                .ne(descriptions.iter().copied())
            {
                // Publish only after all descriptions have embedded successfully.
                model.tool_descriptions = descriptions
                    .iter()
                    .map(|s| model.embed(s).map(|vector| (s.to_string(), vector)))
                    .collect::<std::result::Result<_, _>>()?;
            }
            // MiniLM normalizes all vectors. Sum in f64 to limit rounding near thresholds.
            Ok(
                config.select(model.tool_descriptions.iter().map(|(_, vector)| {
                    query
                        .iter()
                        .zip(vector)
                        .map(|(&x, &y)| f64::from(x) * f64::from(y))
                        .sum::<f64>()
                        .clamp(-1., 1.)
                })),
            )
        })
        .map_err(error)?;
    let Some(index) = selected else {
        return Ok(Value::Null);
    };
    let tool = &tools[index];
    let parameters = &tool["parameters"];
    let arguments = if parameters["properties"]
        .as_object()
        .is_some_and(|p| p.is_empty())
    {
        json!({})
    } else {
        let instruction = format!("Extract arguments for the selected tool. Return only a JSON object matching its parameters. Tool: {tool}");
        decode(v, prompt, &object(parameters)?, &instruction)?
    };
    Ok(json!({"name": tool["name"], "arguments": arguments}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> Value {
        let parameters = json!({"type":"object","properties":{}});
        json!({
            "op":"chat.tools",
            "prompt":"What time does my train depart?",
            "toolRouting":{"modelPath":"/missing"},
            "tools":[
                {"name":"train","description":"What time does my train depart?", "parameters":parameters},
                {"name":"recipe","description":"How do I make pancakes?", "parameters":parameters}
            ]
        })
    }

    #[test]
    fn declines_low_scores_close_matches_and_ties() {
        let value = json!({"modelPath":"."});
        let routing = Routing::deserialize(&value).unwrap();
        assert_eq!(routing.select([0.44].into_iter()), None);
        assert_eq!(routing.select([0.45].into_iter()), Some(0));
        assert_eq!(routing.select([0.8, 0.79, 0.2].into_iter()), None);
        assert_eq!(routing.select([0.2, 0.79, 0.8].into_iter()), None);
        assert_eq!(routing.select([0.2, 0.95, 0.8].into_iter()), Some(1));
        assert_eq!(routing.select([0.95, f64::NAN].into_iter()), None);
        let explicit = Routing {
            min_margin: 0.,
            ..routing
        };
        assert_eq!(explicit.select([0.8, 0.8].into_iter()), None);
    }

    #[test]
    fn validates_before_loading_the_encoder() {
        let mut v = request();
        for config in [
            json!(null),
            json!({"modelPath":""}),
            json!({"modelPath":"x","minSimilarity":1.1}),
            json!({"modelPath":"x","minMargin":-0.1}),
            json!({"modelPath":"x","minMargin":null}),
            json!({"modelPath":"x","margin":0.1}),
        ] {
            v["toolRouting"] = config;
            let err = crate::execute(v.to_string()).unwrap_err();
            assert!(err.to_string().contains("toolRouting"), "{err}");
        }
        let mut v = request();
        for choice in ["required", "train"] {
            v["toolChoice"] = json!(choice);
            let err = crate::execute(v.to_string()).unwrap_err();
            assert!(err.to_string().contains("auto toolChoice"), "{err}");
        }
        v["toolChoice"] = json!("auto");
        v["tools"][1]["description"] = json!(" ");
        let err = crate::execute(v.to_string()).unwrap_err();
        assert!(err.to_string().contains("non-empty descriptions"), "{err}");
        v["tools"][1]["parameters"] = json!({"type":"string"});
        let err = crate::execute(v.to_string()).unwrap_err();
        assert!(err.to_string().contains("INVALID_SCHEMA"), "{err}");
    }

    #[test]
    #[ignore = "requires MiniLM and ONNX Runtime. Portable builds also need SmolLM2"]
    fn real_routing_uses_only_the_chosen_schema_and_never_truncates() {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/parity");
        let run = |v: &Value| -> Result<Value> {
            Ok(serde_json::from_str(&crate::execute(v.to_string())?).unwrap())
        };
        let mut v = request();
        v["toolRouting"]["modelPath"] = json!(fixture.join("language/minilm"));
        let selected = json!({"name":"train","arguments":{}});
        assert_eq!(run(&v).unwrap(), selected);
        // Reorder with the same model session and ensure cache alignment.
        v["tools"].as_array_mut().unwrap().reverse();
        assert_eq!(run(&v).unwrap(), selected);
        let mut tied = v.clone();
        tied["tools"][0]["description"] = v["prompt"].clone();
        assert!(run(&tied).unwrap().is_null());
        let mut long = v.clone();
        long["tools"][0]["description"] = json!("word ".repeat(300));
        assert!(run(&long)
            .unwrap_err()
            .to_string()
            .contains("sequence length"));
        long = v.clone();
        long["prompt"] = json!("word ".repeat(300));
        assert!(run(&long)
            .unwrap_err()
            .to_string()
            .contains("sequence length"));
        assert_eq!(run(&v).unwrap(), selected);
        v["tools"][1]["parameters"]["properties"] =
            json!({"mode":{"type":"string","enum":["rail"]}});
        assert!(run(&v).unwrap_err().to_string().contains("modelPath"));
        #[cfg(feature = "portable-chat")]
        {
            v["modelPath"] = json!(fixture.join("chat"));
            assert_eq!(
                run(&v).unwrap(),
                json!({"name":"train","arguments":{"mode":"rail"}})
            );
        }
    }
}
