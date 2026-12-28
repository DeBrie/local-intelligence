//! Share exact feature extraction between the SDK and the offline fitter.
//! TSV input comes only from the paired Python script's local examples.
#[path = "../../rust/sdk/src/hybrid/semantic/features.rs"]
mod features;

use std::io::{self, BufRead};

fn main() {
    let probes = std::env::args().nth(1).as_deref() == Some("--probes");
    for line in io::stdin().lock().lines() {
        let line = line.unwrap();
        let mut fields = line.split('\t');
        let question = fields.next().unwrap();
        let quote = fields.next().unwrap();
        if probes {
            println!("{}", features::probes(question, quote).join("\t"));
            continue;
        }
        let contrasts = fields
            .next()
            .unwrap()
            .split_whitespace()
            .map(|s| s.parse().unwrap())
            .collect::<Vec<_>>();
        let values = fields
            .map(|s| s.parse::<f64>().unwrap())
            .collect::<Vec<_>>();
        let scores = values
            .chunks_exact(3)
            .map(|row| features::Score {
                passage: row[0],
                sentence: row[1],
                similarity: row[2],
            })
            .collect::<Vec<_>>();
        if let Some((row, allowed)) =
            features::extract(question, quote, scores[0], &scores[1..], &contrasts)
        {
            println!("[{allowed},{row:?}]");
        } else {
            println!("null");
        }
    }
}
