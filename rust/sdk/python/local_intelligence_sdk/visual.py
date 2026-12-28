"""Optional, local Python inference. Importing the SDK does not import PyTorch."""
import json
from io import BytesIO
from pathlib import Path


def _directory(folder, manifest, field, expected):
    root = Path(folder).resolve(strict=True)
    if not root.is_dir():
        raise ValueError("Expected a local model directory")
    config = json.loads((root / manifest).read_text(encoding="utf-8"))
    if not isinstance(config, dict) or config.get(field) != expected:
        raise ValueError(f"Expected a local {expected} model")
    return root


def _prompt(text):
    if not isinstance(text, str) or not text.strip() or len(text) > 4096:
        raise ValueError("Expected a prompt of 1–4096 characters")


def _range(value, name, low, high):
    if type(value) is not int or not low <= value <= high:
        raise ValueError(f"{name} must be an integer in [{low}, {high}]")


class VisionLanguageModel:
    """Ask questions about local images with a provisioned Idefics3/SmolVLM model."""

    def __init__(self, folder, *, device="cpu"):
        root = _directory(folder, "config.json", "model_type", "idefics3")
        from transformers import Idefics3ForConditionalGeneration, Idefics3Processor

        self.processor = Idefics3Processor.from_pretrained(root, local_files_only=True)
        self.model = Idefics3ForConditionalGeneration.from_pretrained(
            root, local_files_only=True, use_safetensors=True
        ).to(device).eval()

    def ask(self, image_path, question: str, *, max_tokens: int = 128) -> str:
        """Return just the generated answer. Accept a single local JPEG, PNG or WebP."""
        return self._answer(Path(image_path), question, max_tokens, None)["text"].strip()

    def complete(self, image: bytes, question: str, *, max_tokens=128, on_delta=None):
        """Answer a question about a single encoded image in memory, with token usage."""
        if not isinstance(image, bytes) or not 0 < len(image) <= 6 * 1024 * 1024:
            raise ValueError("Expected up to 6 MiB of encoded image bytes")
        return self._answer(BytesIO(image), question, max_tokens, on_delta)

    def _answer(self, file, question, max_tokens, on_delta):
        _prompt(question)
        _range(max_tokens, "max_tokens", 1, 512)
        if any(token in question for token in self.processor.tokenizer.all_special_tokens):
            raise ValueError("Question contains a reserved model token")
        import torch
        from PIL import Image, ImageOps
        from transformers import TextStreamer

        class Stream(TextStreamer):
            def on_finalized_text(self, text, stream_end=False):
                if text and on_delta(text) is False:
                    raise ValueError("Generation cancelled")

        try:
            with Image.open(file, formats=["JPEG", "PNG", "WEBP"]) as source:
                if source.width * source.height > 16_000_000 or getattr(source, "n_frames", 1) != 1:
                    raise ValueError("Expected a single frame up to 16 megapixels")
                image = ImageOps.exif_transpose(source).convert("RGB")
        except (OSError, Image.DecompressionBombError) as error:
            raise ValueError("Invalid image") from error
        messages = [{"role": "user", "content": [
            {"type": "image"}, {"type": "text", "text": question}
        ]}]
        prompt = self.processor.apply_chat_template(messages, add_generation_prompt=True,
                                                    tokenize=False)
        inputs = self.processor(text=prompt, images=[image], return_tensors="pt")
        inputs = inputs.to(self.model.device)
        count = inputs["input_ids"].shape[1]
        streamer = Stream(self.processor.tokenizer, skip_prompt=True,
                          skip_special_tokens=True) if on_delta else None
        with torch.inference_mode():
            output = self.model.generate(**inputs, max_new_tokens=max_tokens, do_sample=False,
                                         streamer=streamer)
        tokens = output[0, count:]
        eos = self.model.generation_config.eos_token_id
        stopped = len(tokens) < max_tokens or tokens[-1].item() in (eos if isinstance(eos, list) else [eos])
        return {"text": self.processor.decode(tokens, skip_special_tokens=True),
                "finishReason": "stop" if stopped else "length",
                "usage": {"prompt_tokens": count, "completion_tokens": len(tokens),
                          "total_tokens": count + len(tokens)}}


class ImageGenerator:
    """Run a local StableDiffusionPipeline with independently seeded requests."""

    def __init__(self, folder, *, device="cpu"):
        root = _directory(folder, "model_index.json", "_class_name", "StableDiffusionPipeline")
        from diffusers import StableDiffusionPipeline

        self.pipeline = StableDiffusionPipeline.from_pretrained(
            str(root), local_files_only=True, use_safetensors=True
        ).to(device)
        self.pipeline.set_progress_bar_config(disable=True)

    def generate(self, prompt: str, *, seed: int = 0, steps: int = 25,
                 width: int = 512, height: int = 512):
        """Return a PIL image. The caller decides whether and where to save it."""
        _prompt(prompt)
        _range(seed, "seed", 0, 2**63 - 1)
        _range(steps, "steps", 1, 100)
        for name, value in (("width", width), ("height", height)):
            _range(value, name, 64, 1024)
            if value % 8:
                raise ValueError(f"{name} must be divisible by 8")
        import torch

        with torch.inference_mode():
            result = self.pipeline(
                prompt, generator=torch.Generator(device="cpu").manual_seed(seed),
                num_inference_steps=steps, width=width, height=height, output_type="pil"
            )
        if result.nsfw_content_detected and result.nsfw_content_detected[0]:
            raise ValueError("Image rejected by the model's safety checker")
        return result.images[0]
