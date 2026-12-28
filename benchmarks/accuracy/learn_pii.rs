//! Offline, CPU-only maximum conditional likelihood with sparse AdaGrad.
//! Compile with learn_pii.py. No additional Rust dependencies are needed.
#[path = "../../rust/sdk/src/pii/learned/sequence.rs"]
mod learned;

use learned::{features, infer, tokens, Token, MAGIC, NODE, SCALE, SIZE};
use std::io::{Read, Write};

struct Record {
    input: Vec<Token>,
    tags: Vec<bool>,
    values: Vec<(usize, usize)>,
}

fn read(data: &mut impl Read) -> (Vec<Record>, Vec<Record>) {
    fn number(data: &mut impl Read) -> usize {
        let mut word = [0; 4];
        data.read_exact(&mut word).unwrap();
        u32::from_le_bytes(word) as usize
    }
    let mut train = Vec::new();
    let mut validation = Vec::new();
    loop {
        let mut dev = [0; 4];
        if data.read_exact(&mut dev).is_err() {
            break;
        }
        let size = number(data);
        let n = number(data);
        let mut bytes = vec![0; size];
        data.read_exact(&mut bytes).unwrap();
        let text = std::str::from_utf8(&bytes).unwrap();
        let values = (0..n)
            .map(|_| (number(data), number(data)))
            .collect::<Vec<_>>();
        let input = tokens(text).collect::<Vec<_>>();
        let tags = input
            .iter()
            .map(|t| values.iter().any(|&(a, b)| a < t.end && b > t.start))
            .collect();
        let item = Record {
            input,
            tags,
            values,
        };
        if dev[0] != 0 {
            validation.push(item);
        } else {
            train.push(item);
        }
    }
    (train, validation)
}

#[derive(Clone, Copy, Default)]
struct Weight {
    w: f32,
    square: f32,
}

fn update(row: &Record, weights: &mut [Weight]) {
    let scores = infer(&row.input, |k| weights[k].w);
    for (i, (score, &gold)) in scores.into_iter().zip(&row.tags).enumerate() {
        let residual = gold as u8 as f32 - score.0;
        let transition = (gold && i > 0 && row.tags[i - 1]) as u8 as f32 - score.1;
        if residual.abs() + transition.abs() < 0.0001 {
            continue;
        }
        for (n, k) in features(&row.input, i).into_iter().enumerate() {
            let g = if n < NODE { residual } else { transition };
            let t = &mut weights[k];
            t.square += g * g;
            t.w += 0.15 * g / (0.1 + t.square).sqrt();
        }
    }
}

fn validate(rows: &[Record], weights: &[u8]) {
    let mut totals = [(0usize, 0usize, 0usize, 0usize, 0usize); 6];
    let cutoffs = [0.15, 0.25, 0.4, 0.55, 0.7, 0.85];
    for row in rows {
        let scores = infer(&row.input, |k| weights[k] as i8 as f32 / SCALE);
        for (counts, threshold) in totals.iter_mut().zip(cutoffs) {
            let (tp, fp, miss, covered, total) = counts;
            for (truth, p) in row.tags.iter().zip(&scores) {
                match (*truth, p.0 >= threshold) {
                    (true, true) => *tp += 1,
                    (false, true) => *fp += 1,
                    (true, false) => *miss += 1,
                    _ => (),
                }
            }
            for &(a, b) in &row.values {
                *total += 1;
                if row
                    .input
                    .iter()
                    .zip(&scores)
                    .all(|(token, p)| token.start >= b || token.end <= a || p.0 >= threshold)
                {
                    *covered += 1;
                }
            }
        }
    }
    for ((tp, fp, miss, covered, total), threshold) in totals.into_iter().zip(cutoffs) {
        println!(
            "{threshold} token precision {:.4} recall {:.4}, annotations with all tokens covered {covered}/{total} ({:.4})",
            tp as f64 / (tp+fp) as f64,
            tp as f64 / (tp+miss) as f64,
            covered as f64 / total as f64
        );
    }
}

fn main() {
    let time = std::time::Instant::now();
    let path = std::env::args_os().nth(1).unwrap();
    let (mut train, dev) = read(&mut std::io::stdin().lock());
    assert!(!train.is_empty() && !dev.is_empty());
    println!("train={} dev={}", train.len(), dev.len());
    let mut weights = vec![Weight::default(); SIZE];
    let mut seed = 718u32;
    for epoch in 1..=4 {
        for i in (1..train.len()).rev() {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            train.swap(i, seed as usize % (i + 1));
        }
        for row in &train {
            update(row, &mut weights);
        }
        let quantized = weights
            .iter()
            .map(|v| (v.w * SCALE).round() as i8 as u8)
            .collect::<Vec<_>>();
        println!("epoch {epoch} {:?}", time.elapsed());
        validate(&dev, &quantized);
        if epoch != 4 {
            continue;
        }
        let mut file = std::fs::File::create(&path).unwrap();
        file.write_all(MAGIC).unwrap();
        file.write_all(&quantized).unwrap();
    }
}
