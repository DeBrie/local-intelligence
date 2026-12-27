//! Constrained greedy decoding for a closed subset of JSON Schema.
//! Inputs are application-defined schemas. No raw regex or model-supplied code.
use super::{error, SdkError};
use local_intelligence::Error;
use regex_automata::{
    dfa::{dense, Automaton},
    util::primitives::StateID,
    Input,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};

#[cfg(feature = "language")]
mod routing;

type Result<T> = std::result::Result<T, SdkError>;
const INVALID: &str = "INVALID_SCHEMA: use closed typed objects, arrays or scalar types";
const SIZE: usize = 32768;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Schema {
    #[serde(rename = "type")]
    kind: String,
    properties: Option<BTreeMap<String, Schema>>,
    required: Option<Vec<String>>,
    additional_properties: Option<bool>,
    items: Option<Box<Schema>>,
    min_length: Option<usize>,
    max_length: Option<usize>,
    #[serde(rename = "enum")]
    choices: Option<Vec<Value>>,
    #[serde(rename = "description")]
    _description: Option<String>,
}

fn literal(v: &Value) -> String {
    regex::escape(&v.to_string())
}

impl Schema {
    fn pattern(&self, depth: usize) -> Result<String> {
        let min = self.min_length.unwrap_or(0);
        let max = self.max_length;
        if depth > 8
            || (self.kind != "string" && (self.min_length.is_some() || max.is_some()))
            || min > 1024
            || max.is_some_and(|n| n < min || n > 1024)
            || self.additional_properties == Some(true)
            || (self.kind != "object"
                && (self.properties.is_some()
                    || self.required.is_some()
                    || self.additional_properties.is_some()))
            || (self.kind != "array" && self.items.is_some())
        {
            return Err(error(INVALID));
        }
        let base = match self.kind.as_str() {
            "object" => {
                let properties = self.properties.as_ref().ok_or_else(|| error(INVALID))?;
                let required = self.required.as_deref().unwrap_or_default();
                if properties.len() > 64
                    || required.iter().any(|key| !properties.contains_key(key))
                    || required.iter().collect::<HashSet<_>>().len() != required.len()
                {
                    return Err(error(INVALID));
                }
                // Canonical key order bounds DFA size. When the schema allows
                // every field to be omitted we emit all fields for extraction.
                let mut fields = properties.iter().collect::<Vec<_>>();
                fields.sort_by_key(|(key, _)| !required.contains(key));
                let mut body = String::new();
                for (key, child) in fields {
                    let field = format!("{}:{}", literal(&json!(key)), child.pattern(depth + 1)?);
                    if !required.is_empty() && !required.contains(key) {
                        body.push_str(&format!("(?:,{field})?"));
                    } else {
                        if !body.is_empty() {
                            body.push(',');
                        }
                        body.push_str(&field);
                    }
                }
                format!(r"\{{{body}\}}")
            }
            "array" => {
                let item = self
                    .items
                    .as_ref()
                    .ok_or_else(|| error(INVALID))?
                    .pattern(depth + 1)?;
                format!(r"\[(?:{item}(?:,{item})*)?\]")
            }
            "string" => {
                let end = max.map(|n| n.to_string()).unwrap_or_default();
                format!(r#""(?:[^"\\\x00-\x1f]|\\["\\/bfnrt]){{{min},{end}}}""#)
            }
            "integer" => r"-?(?:0|[1-9][0-9]*)".into(),
            "number" => r"-?(?:0|[1-9][0-9]*)(?:\.[0-9]+)?(?:[eE][+-]?[0-9]+)?".into(),
            "boolean" => "(?:true|false)".into(),
            "null" => "null".into(),
            _ => return Err(error(INVALID)),
        };
        if base.len() > SIZE {
            return Err(error(INVALID));
        }
        let Some(choices) = &self.choices else {
            return Ok(base);
        };
        if choices.is_empty()
            || choices.len() > 128
            || choices.iter().any(|v| !match self.kind.as_str() {
                "string" => v.as_str().is_some_and(|s| {
                    (min..=max.unwrap_or(usize::MAX)).contains(&s.chars().count())
                }),
                "integer" => v.is_i64() || v.is_u64(),
                "number" => v.is_number(),
                "boolean" => v.is_boolean(),
                "null" => v.is_null(),
                _ => false,
            })
        {
            return Err(error(INVALID));
        }
        Ok(format!(
            "(?:{})",
            choices.iter().map(literal).collect::<Vec<_>>().join("|")
        ))
    }
}

fn object(schema: &Value) -> Result<String> {
    let schema = Schema::deserialize(schema).map_err(|_| error(INVALID))?;
    if schema.kind != "object" {
        return Err(error(INVALID));
    }
    schema.pattern(0)
}

fn tools_pattern(tools: &Value, choice: &str) -> Result<String> {
    let tools = tools
        .as_array()
        .filter(|v| (1..=32).contains(&v.len()))
        .ok_or_else(|| error("Expected 1-32 tools"))?;
    let mut names = HashSet::new();
    let mut variants = Vec::new();
    for tool in tools {
        let name = tool["name"]
            .as_str()
            .ok_or_else(|| error("Expected tool name"))?;
        if name.is_empty()
            || name.len() > 64
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
            || !names.insert(name)
            || matches!(
                name,
                "auto" | "required" | "__proto__" | "constructor" | "prototype"
            )
            || tool.get("description").is_some_and(|d| !d.is_string())
        {
            return Err(error("Invalid or duplicate tool name or description"));
        }
        let args = object(&tool["parameters"])?;
        if matches!(choice, "auto" | "required") || name == choice {
            variants.push(format!(r#"\{{"name":"{name}","arguments":{args}\}}"#));
        }
    }
    if choice == "auto" {
        variants.push("null".into());
    }
    if variants.is_empty() {
        return Err(error("Unknown toolChoice"));
    }
    Ok(format!("(?:{})", variants.join("|")))
}

/// The DFA consumes bytes, including incomplete UTF-8 at token boundaries.
/// A partial value never crosses the public request boundary.
pub(super) struct Decoder {
    dfa: dense::DFA<Vec<u32>>,
    state: StateID,
}

impl Decoder {
    fn new(pattern: &str) -> Result<Self> {
        if pattern.len() > SIZE {
            return Err(error(INVALID));
        }
        let dfa = dense::Builder::new()
            .configure(
                dense::Config::new()
                    .dfa_size_limit(Some(4 << 20))
                    .determinize_size_limit(Some(8 << 20)),
            )
            .build(&format!(r"\A(?:{pattern})\z"))
            .map_err(|_| error(INVALID))?;
        let state = dfa.start_state_forward(&Input::new(b"")).map_err(error)?;
        Ok(Self { dfa, state })
    }
    pub(super) fn complete(&self) -> bool {
        self.dfa.is_match_state(self.dfa.next_eoi_state(self.state))
    }
    pub(super) fn select<B: AsRef<[u8]>>(
        &mut self,
        logits: &[f32],
        piece: impl Fn(usize) -> B,
    ) -> std::result::Result<Option<usize>, Error> {
        if self.complete() {
            return Ok(None);
        }
        let mut best = f32::NEG_INFINITY;
        let mut selected = None;
        for (i, &score) in logits.iter().enumerate() {
            if !score.is_finite() || score <= best {
                continue;
            }
            let bytes = piece(i);
            let bytes = bytes.as_ref();
            if bytes.is_empty() {
                continue;
            }
            let mut next = self.state;
            for &byte in bytes {
                next = self.dfa.next_state(next, byte);
                if self.dfa.is_dead_state(next) {
                    break;
                }
            }
            if !self.dfa.is_dead_state(next) {
                best = score;
                selected = Some((i, next));
            }
        }
        let (id, next) = selected.ok_or(Error::Invalid("No valid JSON token"))?;
        self.state = next;
        Ok(Some(id))
    }
}

pub(super) fn execute(v: &Value) -> Result<Value> {
    let prompt = v["prompt"]
        .as_str()
        .filter(|p| !p.trim().is_empty())
        .ok_or_else(|| error("Expected non-empty prompt"))?;
    let tools = v["op"] == "chat.tools";
    let specification = if tools { &v["tools"] } else { &v["schema"] };
    if specification.to_string().len() > SIZE {
        return Err(error(INVALID));
    }
    if v.get("toolRouting").is_some() && !tools {
        return Err(error("toolRouting requires chat.tools"));
    }
    let (pattern, instruction) = if tools {
        let choice = v
            .get("toolChoice")
            .map(|c| {
                c.as_str()
                    .ok_or_else(|| error("Expected string toolChoice"))
            })
            .transpose()?
            .unwrap_or("auto");
        // Validate every tool, including those the router might skip.
        let pattern = tools_pattern(specification, choice)?;
        if v.get("toolRouting").is_some() {
            if choice != "auto" {
                return Err(error("toolRouting requires auto toolChoice"));
            }
            #[cfg(not(feature = "language"))]
            return Err(error("toolRouting requires the language feature"));
            #[cfg(feature = "language")]
            return routing::route(v, prompt, &v["toolRouting"]);
        }
        (
            pattern,
            format!(
                r#"Select one tool for the request. Return only JSON {{"name":"tool","arguments":{{}}}}. Selection: {choice}. For auto, return null if none apply. Tools: {specification}"#
            ),
        )
    } else {
        (
            object(specification)?,
            format!("Return only a JSON object matching this schema: {specification}"),
        )
    };
    decode(v, prompt, &pattern, &instruction)
}

fn decode(v: &Value, prompt: &str, pattern: &str, instruction: &str) -> Result<Value> {
    let mut decoder = Decoder::new(pattern)?;
    let output = super::generate_filtered(
        v,
        &format!("{instruction}\nRequest: {prompt}"),
        Some(&mut decoder),
        |_| true,
    )?;
    if !decoder.complete() {
        return Err(error("INCOMPLETE_OUTPUT: increase maxTokens"));
    }
    serde_json::from_str(&output).map_err(|_| error("Invalid JSON output"))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn accepts(pattern: &str, s: &str) -> bool {
        let mut d = Decoder::new(pattern).unwrap();
        d.select(&[1.], |_| s.as_bytes()).is_ok() && d.complete()
    }
    #[test]
    #[cfg(not(feature = "language"))]
    fn unavailable_routing_never_falls_through_to_generation() {
        let v = json!({
            "op":"chat.tools", "prompt":"Find the train",
            "tools":[{"name":"train","description":"Find departures","parameters":{"type":"object","properties":{}}}],
            "toolRouting":{"modelPath":"/missing"}
        });
        assert!(execute(&v)
            .unwrap_err()
            .to_string()
            .contains("language feature"));
    }

    #[test]
    fn rejects_unknown_constraints_and_wrong_types() {
        for invalid in [
            json!({"type":"object","properties":{},"required":["x"]}),
            json!({"type":"object","properties":{"a":{"type":"number","enum":["x"]}}}),
            json!({"type":"object","properties":{},"additionalProperties":true}),
            json!({"type":"object","properties":{"x":{"type":"string","pattern":"x"}}}),
        ] {
            assert!(object(&invalid).is_err());
        }
    }
    #[test]
    fn enforces_unicode_string_limits_including_escaped_characters() {
        let p=object(&json!({"type":"object","properties":{"a":{"type":"string","minLength":1,"maxLength":2}}})).unwrap();
        assert!(accepts(&p, r#"{"a":"🌱\""}"#));
        assert!(!accepts(&p, r#"{"a":""}"#));
        assert!(!accepts(&p, r#"{"a":"abc"}"#));
        assert!(object(
            &json!({"type":"object","properties":{"a":{"type":"string","enum":[""],"minLength":1}}})
        )
        .is_err());
    }
    #[test]
    fn nested_fields_and_utf8_are_constrained() {
        let p=object(&json!({"type":"object","properties":{"a":{"type":"array","items":{"type":"integer"}},"b":{"type":"string"},"other":{"type":"boolean"}},"required":["a","b"]})).unwrap();
        assert!(accepts(&p, r#"{"a":[1,-2],"b":"🌱\"","other":false}"#));
        assert!(accepts(&p, r#"{"a":[],"b":"ok"}"#));
        assert!(!accepts(&p, r#"{"a":[1.2],"b":""}"#));
        assert!(!accepts(&p, r#"{"a":[]}"#));
        assert!(!accepts(&p, r#"{"a":[],"b":"foo","c":3}"#));
        let mut d = Decoder::new(&p).unwrap();
        for b in r#"{"a":[],"b":"🌱"}"#.bytes() {
            d.select(&[1.], |_| [b]).unwrap();
        }
        assert!(d.complete());
    }
    #[test]
    fn only_a_declared_tool_and_its_arguments_can_be_selected() {
        let tools = json!([{"name":"lookup","parameters":{"type":"object","properties":{"city":{"type":"string","enum":["Paris"]}}}},{"name":"exit","parameters":{"type":"object","properties":{}}}]);
        let p = tools_pattern(&tools, "lookup").unwrap();
        assert!(accepts(
            &p,
            r#"{"name":"lookup","arguments":{"city":"Paris"}}"#
        ));
        assert!(!accepts(
            &p,
            r#"{"name":"lookup","arguments":{"city":"London"}}"#
        ));
        assert!(!accepts(&p, r#"{"name":"exit","arguments":{}}"#));
        assert!(!accepts(&p, "null"));
        assert!(accepts(&tools_pattern(&tools, "auto").unwrap(), "null"));
        assert!(tools_pattern(&tools, "other").is_err());
        assert!(tools_pattern(&json!([tools[0], tools[0]]), "auto").is_err());
    }
    #[test]
    fn skips_invalid_high_scores_and_stops_after_completion() {
        let mut d = Decoder::new(r"\{\}").unwrap();
        assert_eq!(
            d.select(&[8., 3., 5.], |i| ["[]{", "{}", "{}extra"][i])
                .unwrap(),
            Some(1)
        );
        assert_eq!(d.select(&[1.], |_| "x").unwrap(), None);
    }
}
