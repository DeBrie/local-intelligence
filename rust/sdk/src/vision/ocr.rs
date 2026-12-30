//! PP-OCRv4 for upright text. The detector predicts shrunken text regions.
//! Expand connected regions, then recognize the original pixels with CTC.
mod tables;
use super::{best, error, infer, input, session, Bounds, Result};
use image::{imageops, RgbImage};
use serde_json::{json, Value};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Debug)]
struct Region {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

fn regions(mut scores: Vec<f32>, width: usize, height: usize) -> Result<Vec<Region>> {
    let mut stack = Vec::new();
    let mut boxes = Vec::new();
    for start in 0..scores.len() {
        if scores[start] < 0.3 {
            continue;
        }
        stack.push(start);
        let mut sum = scores[start];
        scores[start] = 0.;
        let mut count = 0;
        let (mut left, mut top, mut right, mut bottom) = (width, height, 0, 0);
        while let Some(i) = stack.pop() {
            count += 1;
            let (x, y) = (i % width, i / width);
            left = left.min(x);
            right = right.max(x + 1);
            top = top.min(y);
            bottom = bottom.max(y + 1);
            for row in y.saturating_sub(1)..=(y + 1).min(height - 1) {
                for col in x.saturating_sub(1)..=(x + 1).min(width - 1) {
                    let j = row * width + col;
                    if scores[j] >= 0.3 {
                        sum += scores[j];
                        scores[j] = 0.;
                        stack.push(j);
                    }
                }
            }
        }
        let (w, h) = (right - left, bottom - top);
        if w < 3 || h < 3 || sum / (count as f32) < 0.5 {
            continue;
        }
        // Unclip using area / perimeter, bounded by the image edge.
        let margin = ((0.8 * (w * h) as f32 / (w + h) as f32).round() as usize).max(1);
        let x = left.saturating_sub(margin);
        let y = top.saturating_sub(margin);
        boxes.push(Region {
            x: x as u32,
            y: y as u32,
            width: ((right + margin).min(width) - x) as u32,
            height: ((bottom + margin).min(height) - y) as u32,
        });
        if boxes.len() > 256 {
            return Err(error("More than 256 OCR regions, split the page"));
        }
    }
    boxes.sort_by_key(|r| (r.y, r.x));
    // Regions whose centers share a text row are read left-to-right.
    let mut start = 0;
    while start < boxes.len() {
        let line = boxes[start];
        let mut end = start + 1;
        while end < boxes.len() && boxes[end].y < line.y + line.height / 2 {
            end += 1;
        }
        boxes[start..end].sort_by_key(|b| b.x);
        start = end;
    }
    Ok(boxes)
}

fn decode(scores: &[f32], alphabet: &[&str]) -> (String, f32) {
    let mut previous = 0;
    let mut text = String::new();
    let mut sum = 0.;
    let mut count = 0;
    for step in scores.chunks_exact(alphabet.len()) {
        let (index, probability) = best(step);
        if index != 0 && index != previous {
            text.push_str(alphabet[index]);
            sum += probability;
            count += 1;
        }
        previous = index;
    }
    (text, sum / count.max(1) as f32)
}

fn normalize([r, g, b]: [u8; 3]) -> [f32; 3] {
    [b, g, r].map(|v| v as f32 / 127.5 - 1.)
}

pub(super) fn recognize(
    dir: &Path,
    image: &RgbImage,
    threshold: f32,
    include_tables: bool,
    options: local_intelligence::onnx::SessionOptions,
) -> Result<Value> {
    let (w, h) = image.dimensions();
    let scale = (736. / w.min(h) as f32)
        .max(1.)
        .min(1280. / w.max(h) as f32);
    let aligned = |v: u32| ((v as f32 * scale / 32.).round() as u32).max(1) * 32;
    let (dw, dh) = (aligned(w), aligned(h));
    let resized = imageops::resize(image, dw, dh, imageops::Triangle);
    let detector = input(&resized, dw, dh, 0., normalize)?;
    let scores = infer(
        &mut session(&dir.join("det.onnx"), options)?,
        detector,
        &[1, 1, dh.into(), dw.into()],
    )?;
    let boxes = regions(scores, dw as usize, dh as usize)?;
    let mut model = session(&dir.join("rec.onnx"), options)?;
    let dict = model
        .metadata()
        .map_err(error)?
        .custom("character")
        .ok_or_else(|| error("Missing OCR alphabet"))?;
    let alphabet: Vec<_> = std::iter::once("")
        .chain(dict.lines())
        .chain(std::iter::once(" "))
        .collect();
    let mut lines = Vec::new();
    let mut texts = Vec::new();
    let mut accepted = Vec::new();
    for r in boxes {
        let bounds = Bounds {
            x: r.x as f32 / dw as f32,
            y: r.y as f32 / dh as f32,
            width: r.width as f32 / dw as f32,
            height: r.height as f32 / dh as f32,
        };
        let (x, y) = (r.x * w / dw, r.y * h / dh);
        let right = ((r.x + r.width) * w).div_ceil(dw);
        let bottom = ((r.y + r.height) * h).div_ceil(dh);
        let region = imageops::crop_imm(image, x, y, right - x, bottom - y);
        let width = (48 * (right - x)).div_ceil(bottom - y).clamp(1, 1536);
        let rgb = imageops::resize(&*region, width, 48, imageops::Triangle);
        let pixels = input(&rgb, width.max(320), 48, 0., normalize)?;
        let scores = infer(&mut model, pixels, &[1, -1, alphabet.len() as i64])?;
        let (text, confidence) = decode(&scores, &alphabet);
        if !text.trim().is_empty() && confidence >= threshold {
            lines.push(json!({"text":text,"bounds":bounds}));
            texts.push(text);
            if include_tables {
                accepted.push(r);
            }
        }
    }
    let mut result = json!({"text":texts.join("\n"),"lines":lines});
    if include_tables {
        result["tables"] = json!(tables::detect(&accepted));
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ctc_repeated_after_blank() {
        assert_eq!(
            decode(&[0., 1., 0., 1., 1., 0., 0., 1.], &["", "a"]),
            ("aa".to_string(), 1.)
        );
    }
    #[test]
    fn connected_regions_are_clamped_to_page() {
        assert_eq!(
            regions(vec![1.; 16], 4, 4).unwrap(),
            [Region {
                x: 0,
                y: 0,
                width: 4,
                height: 4
            }]
        );
        assert!(regions(vec![0.; 16], 4, 4).unwrap().is_empty());
    }
}
