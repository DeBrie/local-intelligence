//! CLIP ViT-B/32 projects photos and short text into the same cosine space.
use super::{decode_image, error, input, Result};
use crate::bpe::{alphabet, Merges};
use image::{imageops, RgbImage};
use local_intelligence::{
    onnx::{session_with_options, SessionOptions},
    Error, SessionCache,
};
use ort::{
    session::{Session, SessionOutputs},
    value::Tensor,
};
use regex::Regex;
use serde_json::{json, Value};
use std::{path::Path, sync::LazyLock, time::Duration};
use unicode_normalization::UnicodeNormalization;

pub(crate) static IMAGES: LazyLock<SessionCache<Session, SessionOptions>> =
    LazyLock::new(Default::default);
pub(crate) static TEXT: LazyLock<SessionCache<(Tokenizer, Session), SessionOptions>> =
    LazyLock::new(Default::default);

pub(crate) fn load_images(
    path: &Path,
    options: SessionOptions,
) -> std::result::Result<Session, Error> {
    session_with_options(&path.join("vision_model_quantized.onnx"), options)
}

pub(crate) fn load_text(
    path: &Path,
    options: SessionOptions,
) -> std::result::Result<(Tokenizer, Session), Error> {
    Ok((
        Tokenizer::load(path)?,
        session_with_options(&path.join("text_model_quantized.onnx"), options)?,
    ))
}

pub(super) fn unload() -> bool {
    IMAGES.unload_if_idle(Duration::ZERO) | TEXT.unload_if_idle(Duration::ZERO)
}

pub(super) fn embed(request: &Value, options: SessionOptions) -> Result<Value> {
    let field = |key: &str| {
        request[key]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| error(format!("Expected non-empty {key}")))
    };
    if request.get("imagePath").is_some() == request.get("text").is_some() {
        return Err(error("Supply exactly one of imagePath or text"));
    }
    let dir = Path::new(field("modelPath")?);
    let vector = if request.get("imagePath").is_some() {
        let pixels = preprocess(&decode_image(field("imagePath")?, true)?)?;
        IMAGES.run_with_options(
            &dir.canonicalize().map_err(error)?,
            options,
            load_images,
            |session| {
                let outputs = session
                    .run(ort::inputs!["pixel_values" => pixels])
                    .map_err(engine)?;
                projection(&outputs, "image_embeds")
            },
        )
    } else {
        let text = field("text")?;
        if text.len() > 4096 {
            return Err(error("CLIP text exceeds 4096 bytes"));
        }
        TEXT.run_with_options(
            &dir.canonicalize().map_err(error)?,
            options,
            load_text,
            |(tokenizer, session)| {
                let ids = tokenizer.encode(text)?;
                let input = Tensor::from_array(([1usize, ids.len()], ids)).map_err(engine)?;
                let outputs = session
                    .run(ort::inputs!["input_ids" => input])
                    .map_err(engine)?;
                projection(&outputs, "text_embeds")
            },
        )
    }
    .map_err(error)?;
    Ok(json!(vector))
}

fn engine(e: impl std::fmt::Display) -> Error {
    Error::Engine(e.to_string())
}

fn projection(outputs: &SessionOutputs<'_>, name: &str) -> std::result::Result<Vec<f32>, Error> {
    let (shape, values) = outputs
        .get(name)
        .ok_or(Error::Invalid("Missing CLIP projection"))?
        .try_extract_tensor::<f32>()
        .map_err(engine)?;
    if shape[..] != [1, 512] {
        return Err(Error::Invalid("Expected a 512-dimensional CLIP projection"));
    }
    normalize(values)
}

fn normalize(values: &[f32]) -> std::result::Result<Vec<f32>, Error> {
    let norm = values.iter().map(|v| v * v).sum::<f32>().sqrt();
    if !norm.is_finite() || norm == 0. {
        return Err(Error::Invalid("Invalid CLIP embedding"));
    }
    Ok(values.iter().map(|v| v / norm).collect())
}

fn preprocess(image: &RgbImage) -> Result<Tensor<f32>> {
    // Crop before bicubic resizing to bound memory even for extreme panoramas.
    let (w, h) = image.dimensions();
    let side = w.min(h);
    let crop = imageops::crop_imm(image, (w - side) / 2, (h - side) / 2, side, side);
    let rgb = imageops::resize(&*crop, 224, 224, imageops::CatmullRom);
    input(&rgb, 224, 224, 0., |[r, g, b]| {
        [
            (r as f32 / 255. - 0.48145466) / 0.26862954,
            (g as f32 / 255. - 0.4578275) / 0.261_302_6,
            (b as f32 / 255. - 0.40821073) / 0.275_777_1,
        ]
    })
}

pub(crate) struct Tokenizer {
    split: Regex,
    bytes: [usize; 256],
    merges: Merges,
}

impl Tokenizer {
    fn load(dir: &Path) -> std::result::Result<Self, Error> {
        let (vocab, merges) = Merges::load(&dir.join("tokenizer.json"), 512)?;
        let invalid = || Error::Invalid("Expected CLIP ViT-B/32 tokenizer");
        if vocab.len() != 49408
            || vocab.get("<|startoftext|>") != Some(&49406)
            || vocab.get("<|endoftext|>") != Some(&49407)
        {
            return Err(invalid());
        }
        let mut bytes = [0; 256];
        for (byte, symbol) in alphabet() {
            let id = *vocab.get(&symbol.to_string()).ok_or_else(invalid)?;
            if id >= 256 || vocab.get(&format!("{symbol}</w>")) != Some(&(id + 256)) {
                return Err(invalid());
            }
            bytes[byte as usize] = id;
        }
        Ok(Self {
            bytes,
            merges,
            split: Regex::new(r"'s|'t|'re|'ve|'m|'ll|'d|\p{L}+|\p{N}|[^\s\p{L}\p{N}]+")
                .map_err(engine)?,
        })
    }

    fn encode(&self, text: &str) -> std::result::Result<Vec<i64>, Error> {
        let text = text.nfc().flat_map(char::to_lowercase).collect::<String>();
        if text.contains("<|startoftext|>") || text.contains("<|endoftext|>") {
            return Err(Error::Invalid("Reserved CLIP token in text"));
        }
        let mut ids = vec![49406];
        for word in self.split.find_iter(&text) {
            let mut symbols: Vec<_> = word
                .as_str()
                .bytes()
                .map(|b| self.bytes[b as usize])
                .collect();
            // CLIP has a separate byte alphabet for the last byte of each word.
            *symbols.last_mut().unwrap() += 256;
            self.merges.append(symbols, &mut ids);
            if ids.len() > 76 {
                return Err(Error::Invalid("CLIP text exceeds 75 content tokens"));
            }
        }
        ids.push(49407);
        Ok(ids)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_ambiguous_or_invalid_inputs_before_inference() {
        for (input, reason) in [
            (json!({}), "exactly one"),
            (json!({"imagePath":"a","text":"b"}), "exactly one"),
            (json!({"imagePath":null,"text":"b"}), "exactly one"),
            (json!({"imagePath":"  "}), "non-empty imagePath"),
            (json!({"text":12}), "non-empty text"),
            (json!({"text":"   "}), "non-empty text"),
            (json!({"text":"a".repeat(4097)}), "4096 bytes"),
        ] {
            let mut req = input;
            req["op"] = json!("vision.embed");
            req["modelPath"] = json!("missing");
            let err = crate::execute(req.to_string()).unwrap_err();
            assert!(err.to_string().contains(reason), "{err}");
        }
    }

    #[test]
    fn rotates_picker_photos_without_changing_box_coordinates() {
        use image::{codecs::jpeg::JpegEncoder, ExtendedColorType, ImageEncoder};
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut encoder = JpegEncoder::new(file.as_file());
        // Little-endian TIFF with one orientation tag (6 = 90 degrees clockwise).
        encoder
            .set_exif_metadata(vec![
                73, 73, 42, 0, 8, 0, 0, 0, 1, 0, 18, 1, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0,
            ])
            .unwrap();
        encoder
            .write_image(&[80; 18], 3, 2, ExtendedColorType::Rgb8)
            .unwrap();
        let path = file.path().to_str().unwrap();
        assert_eq!(decode_image(path, true).unwrap().dimensions(), (2, 3));
        assert_eq!(super::super::read_image(path).unwrap().dimensions(), (3, 2));
    }

    #[test]
    fn only_normalizes_valid_vectors() {
        assert_eq!(normalize(&[3., 4.]).unwrap(), [0.6, 0.8]);
        for invalid in [0., f32::INFINITY, f32::NAN] {
            assert!(normalize(&[invalid]).is_err());
        }
    }

    fn root() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/parity/vision")
    }

    #[test]
    #[ignore = "requires sdks/models/vision/fetch.py --clip-only"]
    fn reference_tokenizer_ids() {
        let tokenizer = Tokenizer::load(&root().join("clip-vit-base-patch32-int8")).unwrap();
        // Reference IDs from Hugging Face tokenizers with the pinned tokenizer.json.
        assert_eq!(
            tokenizer
                .encode("The DOG's  23 cafe\u{301}! 🌱 你好")
                .unwrap(),
            [49406, 518, 1929, 568, 273, 274, 15304, 256, 20665, 47466, 254, 29290, 377, 49407]
        );
        assert_eq!(tokenizer.encode(&"a ".repeat(75)).unwrap().len(), 77);
        assert!(tokenizer.encode(&"a ".repeat(76)).is_err());
        assert!(tokenizer.encode("<|endoftext|>").is_err());
    }

    #[test]
    #[cfg(feature = "retrieval")]
    #[ignore = "requires CLIP, dog.jpg and ORT_DYLIB_PATH"]
    fn search_images_offline() {
        let root = root();
        let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/playground/samples");
        let db = tempfile::tempdir().unwrap();
        let call = |req: Value| -> Value {
            serde_json::from_str(&crate::execute(req.to_string()).unwrap()).unwrap()
        };
        let model = |action: &str| crate::models::manage(action, "vision.embed", &root).unwrap();
        let verified = model("verify");
        assert_eq!(verified["verified"], true);
        let embed = |mut req: Value| {
            req["op"] = json!("vision.embed");
            req["modelRoot"] = json!(root);
            let v = call(req);
            let values = v.as_array().unwrap();
            assert_eq!(values.len(), 512);
            let norm_sq: f64 = values.iter().map(|x| x.as_f64().unwrap().powi(2)).sum();
            assert!((norm_sq - 1.).abs() < 1e-5);
            v
        };
        let mut index = json!({"op":"vector.upsert","databasePath":db.path().join("images.db"),
            "modelId":verified["id"],"embeddingDimensions":512});
        let retriever = embed(json!({"imagePath":samples.join("retriever.jpg")}));
        assert_eq!(model("status")["loaded"], true);
        let ticket = embed(json!({"imagePath":samples.join("ticket.png")}));
        index["entries"] =
            json!([{"id":"photo","embedding":retriever},{"id":"ticket","embedding":ticket}]);
        assert_eq!(call(index.clone())["added"], 2);
        index.as_object_mut().unwrap().remove("entries");
        index["op"] = json!("vector.search");
        for (input, expected) in [
            (json!({"text":"a golden retriever"}), "photo"),
            (json!({"text":"a train ticket"}), "ticket"),
            (json!({"imagePath":root.join("dog.jpg")}), "photo"),
        ] {
            index["embedding"] = embed(input);
            let hits = call(index.clone());
            assert_eq!(hits[0]["id"], expected, "{hits}");
        }
        assert_eq!(model("unload")["loaded"], false);
        assert_eq!(model("status")["loaded"], false);
        assert_eq!(model("load")["loaded"], true);
        assert!(unload());
        assert_eq!(model("status")["loaded"], false);
    }
}
