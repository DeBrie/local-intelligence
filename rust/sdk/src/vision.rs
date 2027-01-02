//! Portable preprocessing and output decoding for the graphs in sdks/models/vision.
pub(crate) mod clip;
mod ocr;
use super::{error, session, SdkError};
use image::{imageops, DynamicImage, ImageDecoder, ImageReader, Limits, RgbImage};
use local_intelligence::{onnx::SessionOptions, SessionCache};
use ort::{session::Session, value::Tensor};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{path::Path, sync::LazyLock};

// Compiling an accelerated graph can cost hundreds of warm inferences.
// Keep one session per task, keyed by directory, provider policy and threads.
pub(super) static CLASSIFIER: LazyLock<SessionCache<Session, SessionOptions>> =
    LazyLock::new(Default::default);
static SEGMENTER: LazyLock<SessionCache<Session, SessionOptions>> = LazyLock::new(Default::default);

pub(super) fn load_classifier(
    dir: &Path,
    options: SessionOptions,
) -> std::result::Result<Session, local_intelligence::Error> {
    local_intelligence::onnx::session_with_options(&dir.join("mobilenet.onnx"), options)
}

type Result<T> = std::result::Result<T, SdkError>;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Request<'a> {
    model_path: &'a str,
    image_path: &'a str,
    min_confidence: Option<f32>,
    limit: Option<usize>,
    #[serde(default)]
    include_tables: bool,
}

pub fn unload() -> bool {
    CLASSIFIER.unload_if_idle(std::time::Duration::ZERO)
        | SEGMENTER.unload_if_idle(std::time::Duration::ZERO)
        | clip::unload()
}

pub fn execute(op: &str, request: &Value) -> Result<Value> {
    let options = super::session_options(request)?;
    if op == "vision.embed" {
        return clip::embed(request, options);
    }
    let r = Request::deserialize(request).map_err(error)?;
    if r.model_path.trim().is_empty() || r.image_path.trim().is_empty() {
        return Err(error("Expected modelPath and imagePath"));
    }
    if r.min_confidence.is_some_and(|c| !(0.0..=1.0).contains(&c)) {
        return Err(error("minConfidence must be in [0,1]"));
    }
    if r.limit.is_some_and(|n| !(1..=1000).contains(&n)) {
        return Err(error("limit must be in 1..=1000"));
    }
    let dir = Path::new(r.model_path);
    let image = read_image(r.image_path)?;
    match op {
        "vision.segment" => segment(dir, &image, options),
        "vision.classify" => classify(
            dir,
            &image,
            r.min_confidence.unwrap_or(0.),
            r.limit.unwrap_or(5),
            options,
        ),
        "vision.detect" => detect(
            dir,
            &image,
            r.min_confidence.unwrap_or(0.35),
            r.limit.unwrap_or(100),
            options,
        ),
        "ocr" => ocr::recognize(
            dir,
            &image,
            r.min_confidence.unwrap_or(0.5),
            r.include_tables,
            options,
        ),
        _ => Err(error("Unknown vision operation")),
    }
}

#[cfg(feature = "documents")]
pub(super) fn recognize_page(
    dir: &Path,
    image: &RgbImage,
    options: local_intelligence::onnx::SessionOptions,
    tables: bool,
) -> Result<Value> {
    ocr::recognize(dir, image, 0.5, tables, options)
}

pub(super) fn read_image(path: &str) -> Result<RgbImage> {
    decode_image(path, false)
}

fn decode_image(path: &str, orient: bool) -> Result<RgbImage> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 * 1024 * 1024);
    let mut reader = ImageReader::open(path)
        .map_err(error)?
        .with_guessed_format()
        .map_err(error)?;
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(error)?;
    let (w, h) = decoder.dimensions();
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 24_000_000 {
        return Err(error("Expected a nonempty image up to 24 megapixels"));
    }
    // Phone photo pickers may preserve EXIF rotation. Keep the original pixel
    // coordinates for operations that return boxes over the source image.
    let orientation = orient
        .then(|| decoder.orientation())
        .transpose()
        .map_err(error)?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(error)?;
    if let Some(orientation) = orientation {
        image.apply_orientation(orientation);
    }
    Ok(image.into_rgb8())
}

// Create a planar NCHW tensor with optional right/bottom padding.
fn input(
    image: &RgbImage,
    width: u32,
    height: u32,
    pad: f32,
    normalize: impl Fn([u8; 3]) -> [f32; 3],
) -> Result<Tensor<f32>> {
    let plane = (width * height) as usize;
    let mut data = vec![pad; plane * 3];
    for (x, y, pixel) in image.enumerate_pixels() {
        let i = (y * width + x) as usize;
        for (c, v) in normalize(pixel.0).into_iter().enumerate() {
            data[c * plane + i] = v;
        }
    }
    Tensor::from_array(([1usize, 3, height as usize, width as usize], data)).map_err(error)
}

fn infer(model: &mut Session, pixels: Tensor<f32>, expected: &[i64]) -> Result<Vec<f32>> {
    let outputs = model.run(ort::inputs![pixels]).map_err(error)?;
    if outputs.len() != 1 {
        return Err(error("Expected a single vision output"));
    }
    let (shape, scores) = outputs[0].try_extract_tensor::<f32>().map_err(error)?;
    if shape.len() != expected.len()
        || shape
            .iter()
            .zip(expected)
            .any(|(&n, &m)| n <= 0 || (m != -1 && m != n))
    {
        return Err(error(format!("Unexpected vision output shape {shape:?}")));
    }
    if !scores.iter().all(|v| v.is_finite()) {
        return Err(error("Non-finite model output"));
    }
    Ok(scores.to_vec())
}

fn labels(path: &Path, count: usize) -> Result<Vec<String>> {
    let labels: Vec<_> = std::fs::read_to_string(path)
        .map_err(error)?
        .lines()
        .map(|s| s.trim().to_owned())
        .collect();
    if labels.len() != count || labels.iter().any(String::is_empty) {
        return Err(error(format!(
            "Expected {count} labels at {}",
            path.display()
        )));
    }
    Ok(labels)
}

// SegFormer-B0 ADE20K. Return the native decoder grid so the bridge has
// a fixed payload independent of source resolution. Labels are zero-based.
fn segment(dir: &Path, image: &RgbImage, options: SessionOptions) -> Result<Value> {
    let config: Value =
        serde_json::from_slice(&std::fs::read(dir.join("config.json")).map_err(error)?)
            .map_err(error)?;
    let labels = segmentation_labels(&config)?;
    let resized = imageops::resize(image, 512, 512, imageops::Triangle);
    let pixels = input(&resized, 512, 512, 0., imagenet_pixel)?;
    let dir = dir.canonicalize().map_err(error)?;
    let logits = SEGMENTER
        .run_with_options(
            &dir,
            options,
            |path, opts| {
                local_intelligence::onnx::session_with_options(&path.join("model.onnx"), opts)
            },
            |model| Ok(infer(model, pixels, &[1, 150, 128, 128])),
        )
        .map_err(error)??;
    let mask = class_grid(&logits, 128 * 128);
    Ok(json!({"width":128, "height":128, "labels":labels, "mask":mask}))
}

fn segmentation_labels(config: &Value) -> Result<Vec<&str>> {
    let map = config["id2label"]
        .as_object()
        .filter(|m| m.len() == 150)
        .ok_or_else(|| error("Expected 150 ADE20K labels"))?;
    (0..150)
        .map(|i| {
            map.get(&i.to_string())
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty() && s.len() <= 256)
                .ok_or_else(|| error("Invalid ADE20K label"))
        })
        .collect()
}

fn class_grid(scores: &[f32], area: usize) -> Vec<u8> {
    let mut mask = vec![0; area];
    for (class, plane) in scores.chunks_exact(area).enumerate().skip(1) {
        for (i, &score) in plane.iter().enumerate() {
            if score > scores[mask[i] as usize * area + i] {
                mask[i] = class as u8;
            }
        }
    }
    mask
}

fn imagenet_pixel([r, g, b]: [u8; 3]) -> [f32; 3] {
    [
        (r as f32 / 255. - 0.485) / 0.229,
        (g as f32 / 255. - 0.456) / 0.224,
        (b as f32 / 255. - 0.406) / 0.225,
    ]
}

fn classify(
    dir: &Path,
    image: &RgbImage,
    threshold: f32,
    limit: usize,
    options: local_intelligence::onnx::SessionOptions,
) -> Result<Value> {
    let labels = labels(&dir.join("imagenet.txt"), 1000)?;
    let (w, h) = image.dimensions();
    let side = (w.min(h) * 224 / 256).max(1);
    let crop = imageops::crop_imm(image, (w - side) / 2, (h - side) / 2, side, side);
    let rgb = imageops::resize(&*crop, 224, 224, imageops::Triangle);
    let pixels = input(&rgb, 224, 224, 0., imagenet_pixel)?;
    let dir = dir.canonicalize().map_err(error)?;
    let mut scores = CLASSIFIER
        .run_with_options(&dir, options, load_classifier, |model| {
            Ok(infer(model, pixels, &[1, 1000]))
        })
        .map_err(error)??;
    let (_, maximum) = best(&scores);
    for score in &mut scores {
        *score = (*score - maximum).exp();
    }
    let denominator: f32 = scores.iter().sum();
    for score in &mut scores {
        *score /= denominator;
    }
    let mut ranked: Vec<_> = scores
        .into_iter()
        .enumerate()
        .filter(|(_, s)| *s >= threshold)
        .collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    Ok(Value::Array(
        ranked
            .into_iter()
            .take(limit)
            .map(|(i, confidence)| json!({"label":labels[i],"confidence":confidence}))
            .collect(),
    ))
}

#[derive(Copy, Clone, serde::Serialize)]
struct Bounds {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

impl Bounds {
    fn iou(self, other: Self) -> f32 {
        let w = (self.x + self.width).min(other.x + other.width) - self.x.max(other.x);
        let h = (self.y + self.height).min(other.y + other.height) - self.y.max(other.y);
        let intersection = w.max(0.) * h.max(0.);
        intersection / (self.width * self.height + other.width * other.height - intersection)
    }
}

struct Object {
    class: usize,
    confidence: f32,
    bounds: Bounds,
}

fn detect(
    dir: &Path,
    image: &RgbImage,
    threshold: f32,
    limit: usize,
    options: local_intelligence::onnx::SessionOptions,
) -> Result<Value> {
    let labels = labels(&dir.join("coco.txt"), 80)?;
    let (w, h) = image.dimensions();
    let scale = 640. / w.max(h) as f32;
    let (w, h) = (
        ((w as f32 * scale) as u32).max(1),
        ((h as f32 * scale) as u32).max(1),
    );
    let rgb = imageops::resize(image, w, h, imageops::Triangle);
    let pixels = input(&rgb, 640, 640, 114., |p| p.map(f32::from))?;
    let predictions = infer(
        &mut session(&dir.join("yolox.onnx"), options)?,
        pixels,
        &[1, 8400, 85],
    )?;
    let mut rows = predictions.chunks_exact(85);
    let mut candidates = Vec::new();
    // Decode the three YOLOX feature grids. Discard boxes entirely in padding.
    for stride in [8, 16, 32] {
        let size = 640 / stride;
        for (i, p) in rows.by_ref().take(size * size).enumerate() {
            let (class, probability) = best(&p[5..]);
            let confidence = p[4] * probability;
            if confidence < threshold {
                continue;
            }
            if confidence > 1. {
                return Err(error("Expected object probabilities"));
            }
            let edge = |offset: f32, extent: f32, cell: usize, length: u32| {
                let unit = stride as f32 / length as f32;
                let center = (offset + cell as f32) * unit;
                let radius = extent.exp() * 0.5 * unit;
                (
                    (center - radius).clamp(0., 1.),
                    (center + radius).clamp(0., 1.),
                )
            };
            let (x, right) = edge(p[0], p[2], i % size, w);
            let (y, bottom) = edge(p[1], p[3], i / size, h);
            if right > x && bottom > y {
                candidates.push(Object {
                    class,
                    confidence,
                    bounds: Bounds {
                        x,
                        y,
                        width: right - x,
                        height: bottom - y,
                    },
                });
            }
        }
    }
    candidates.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));
    let mut keep: Vec<Object> = Vec::new();
    for obj in candidates {
        if keep
            .iter()
            .any(|k| k.class == obj.class && k.bounds.iou(obj.bounds) > 0.5)
        {
            continue;
        }
        keep.push(obj);
        if keep.len() == limit {
            break;
        }
    }
    Ok(Value::Array(
        keep.into_iter()
            .map(|obj| {
                json!({
                    "labels":[{"label":labels[obj.class],"confidence":obj.confidence}],
                    "bounds":obj.bounds
                })
            })
            .collect(),
    ))
}

fn best(scores: &[f32]) -> (usize, f32) {
    scores
        .iter()
        .copied()
        .enumerate()
        .fold((0, scores[0]), |a, b| if a.1 >= b.1 { a } else { b })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires LI_SEGFORMER_DIR, dist/parity/vision/dog.jpg and ORT_DYLIB_PATH"]
    fn real_segformer_mask_and_session_lifecycle() {
        use sha2::{Digest, Sha256};
        let model = std::path::PathBuf::from(
            std::env::var_os("LI_SEGFORMER_DIR").expect("See sdks/models/vision/README.md"),
        )
        .canonicalize()
        .unwrap();
        let image = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/parity/vision/dog.jpg");
        for (file, expected) in [
            (
                model.join("model.onnx"),
                "3e5c18a4be395f16646438d54c42377ddc202edfa33d5eced0c9506de75c44c2",
            ),
            (
                image.clone(),
                "f3f87bb8ab3c26c7ecfd3ac60421d7f32b0503d1d6c5baf8bac42ed93d86351a",
            ),
        ] {
            let digest = Sha256::digest(std::fs::read(&file).unwrap());
            assert_eq!(
                format!("{digest:x}"),
                expected,
                "Unexpected fixture {file:?}"
            );
        }
        let request = json!({"modelPath": model, "imagePath": image, "intraOpNumThreads": 1});
        let run = || execute("vision.segment", &request).unwrap();
        let result = run();
        assert_eq!(result["width"], 128);
        assert_eq!(result["height"], 128);
        assert_eq!(result["labels"].as_array().unwrap().len(), 150);
        assert_eq!(result["labels"][126], "animal");
        let mask = result["mask"].as_array().unwrap();
        assert_eq!(mask.len(), 128 * 128);
        assert!(mask.iter().all(|id| id.as_u64().is_some_and(|id| id < 150)));
        // A central animal and broad coverage check tolerate rounding at edges.
        assert_eq!(mask[64 * 128 + 64], 126);
        assert!((5100..=5700).contains(&mask.iter().filter(|id| **id == 126).count()));
        assert!(SEGMENTER.session_at(&model, false).unwrap());
        assert_eq!(run(), result);
        assert!(SEGMENTER.unload_if_idle(std::time::Duration::ZERO));
        assert!(!SEGMENTER.session_at(&model, false).unwrap());
        assert_eq!(run(), result);
        assert!(SEGMENTER.unload_if_idle(std::time::Duration::ZERO));
    }

    #[test]
    fn segmentation_uses_planar_logits_and_keeps_first_tie() {
        let scores = [2., -4., 1., 2., -3., 0., 0., -5., 3.];
        assert_eq!(class_grid(&scores, 3), [0, 1, 2]);
        let mut config = json!({"id2label":{}});
        for id in 0..150 {
            config["id2label"][id.to_string()] = json!(format!("class{id}"));
        }
        assert_eq!(segmentation_labels(&config).unwrap()[12], "class12");
        config["id2label"]["12"] = json!("  ");
        assert!(segmentation_labels(&config).is_err());
        assert!(segmentation_labels(&json!({})).is_err());
    }

    #[test]
    fn rejects_bad_options_before_opening_files() {
        let req = json!({"modelPath":"missing", "imagePath":"missing", "limit":0});
        assert!(execute("vision.detect", &req)
            .unwrap_err()
            .to_string()
            .contains("limit"));
        assert!(execute(
            "ocr",
            &json!({"modelPath":"missing", "imagePath":"missing", "minConfidence":2})
        )
        .unwrap_err()
        .to_string()
        .contains("minConfidence"));
    }
    #[test]
    #[ignore = "requires sdks/models/vision/fetch.py and ORT_DYLIB_PATH"]
    fn real_models() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/parity/vision");
        let request = |op: &str, image: &str| {
            let req = json!({"op": op, "modelPath": path, "imagePath": path.join(image), "intraOpNumThreads": 1});
            let raw = crate::execute(req.to_string()).unwrap();
            serde_json::from_str::<Value>(&raw).unwrap()
        };
        let classes = request("vision.classify", "dog.jpg");
        assert_eq!(classes[0]["label"], "Samoyed");
        assert!(classes[0]["confidence"].as_f64().unwrap() > 0.7);
        assert!(CLASSIFIER
            .session_at(&path.canonicalize().unwrap(), false)
            .unwrap());
        assert_eq!(request("vision.classify", "dog.jpg"), classes);
        let objects = request("vision.detect", "dog.jpg");
        assert_eq!(objects[0]["labels"][0]["label"], "dog");
        assert!(objects[0]["bounds"]["width"].as_f64().unwrap() > 0.7);
        let ocr = request("ocr", "sample.png");
        assert_eq!(ocr["lines"].as_array().unwrap().len(), 12);
        assert!(ocr["text"].as_str().unwrap().contains("quick"));
    }
}
