//! JSONL driver for the public Rust SDK. Compare live deltas to the completed message.
use local_intelligence_sdk::{dispatch, execute};
use serde_json::Value;
use std::io::{self, BufRead};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    for line in io::stdin().lock().lines() {
        let request = line?;
        let fields: Value = serde_json::from_str(&request)?;
        let result = if fields["op"] == "chat" {
            let mut deltas = String::new();
            let response = dispatch(request.clone(), |delta| {
                deltas.push_str(delta);
                true
            })?;
            assert!(!deltas.is_empty());
            assert_eq!(serde_json::from_str::<String>(&response)?, deltas);
            assert_eq!(
                dispatch(request, |_| false).unwrap_err().to_string(),
                "Generation cancelled"
            );
            response
        } else {
            execute(request)?
        };
        println!("{result}");
    }
    Ok(())
}
