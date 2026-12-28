"""Run against the installed wheel. No model or image downloads."""
import json
import os
from pathlib import Path
import socket
import tempfile
import unittest
from unittest.mock import patch

from local_intelligence_sdk.visual import ImageGenerator, VisionLanguageModel


class VisualTest(unittest.TestCase):
    def test_requires_local_model_directories(self):
        with tempfile.TemporaryDirectory() as folder:
            for model, config in [(VisionLanguageModel, "config.json"),
                                  (ImageGenerator, "model_index.json")]:
                with self.assertRaises(FileNotFoundError):
                    model(Path(folder) / "missing")
                (Path(folder) / config).write_text("{}")
                with self.assertRaises(ValueError):
                    model(folder)

    def test_bounds_checked_before_inference(self):
        generator = ImageGenerator.__new__(ImageGenerator)
        for options in ({"steps": True}, {"width": 72.5}, {"height": 99},
                        {"seed": -1}, {"steps": 101}, {"width": 4096}):
            with self.assertRaises(ValueError):
                generator.generate("A green tree", **options)
        model = VisionLanguageModel.__new__(VisionLanguageModel)
        with self.assertRaises(ValueError):
            model.ask("missing.jpg", " ", max_tokens=50)
        with self.assertRaises(ValueError):
            model.ask("missing.jpg", "Describe this", max_tokens=513)

    @unittest.skipUnless(os.getenv("LI_VLM_MODEL"), "set LI_VLM_MODEL for SmolVLM inference")
    @patch.object(socket.socket, "connect", side_effect=AssertionError("unexpected network"))
    def test_local_dog(self, _):
        dog = Path(__file__).resolve().parents[3] / "dist/parity/vision/dog.jpg"
        model = VisionLanguageModel(os.environ["LI_VLM_MODEL"])
        with self.assertRaises(ValueError):
            model.ask(dog, "<image>")
        answer = model.ask(dog, "What animal is in this image?", max_tokens=20)
        self.assertIn("dog", answer.lower())

    @unittest.skipUnless(os.getenv("LI_DIFFUSION_TEST"), "requires the diffusion extra")
    @patch.object(socket.socket, "connect", side_effect=AssertionError("unexpected network"))
    def test_local_diffusion(self, _):
        with tempfile.TemporaryDirectory() as folder:
            tiny_pipeline(Path(folder))
            generator = ImageGenerator(folder)
            image = generator.generate("a", steps=2, seed=3, width=64, height=64)
            self.assertEqual(image.size, (64, 64))
            self.assertEqual(image.mode, "RGB")
            for seed in (3, 4):
                other = generator.generate("a", steps=2, seed=seed, width=64, height=64)
                self.assertEqual(image.tobytes() == other.tobytes(), seed == 3)

    @unittest.skipUnless(os.getenv("LI_DIFFUSION_MODEL"), "set LI_DIFFUSION_MODEL for trained weights")
    @patch.object(socket.socket, "connect", side_effect=AssertionError("unexpected network"))
    def test_trained_diffusion(self, _):
        from PIL import ImageStat
        generator = ImageGenerator(os.environ["LI_DIFFUSION_MODEL"])
        image = generator.generate("A blue lighthouse on a rocky coast at sunrise",
                                   seed=7, steps=12, width=256, height=256)
        self.assertEqual(image.size, (256, 256))
        self.assertEqual(image.mode, "RGB")
        self.assertGreater(ImageStat.Stat(image.convert("L")).stddev[0], 5)


def tiny_pipeline(folder):
    """Create real miniature random-weight components locally for a CPU smoke test."""
    from diffusers import AutoencoderKL, DDIMScheduler, StableDiffusionPipeline, UNet2DConditionModel
    from transformers import CLIPTextConfig, CLIPTextModel, CLIPTokenizer

    vocab = folder / "vocab.json"
    merges = folder / "merges.txt"
    vocab.write_text(json.dumps({"<|startoftext|>": 0, "<|endoftext|>": 1, "a</w>": 2}))
    merges.write_text("#version: 0.2\n")
    tokenizer = CLIPTokenizer(str(vocab), str(merges), model_max_length=8)
    text = CLIPTextModel(CLIPTextConfig(vocab_size=3, hidden_size=16, intermediate_size=32,
                                       num_hidden_layers=1, num_attention_heads=2,
                                       max_position_embeddings=8, bos_token_id=0, eos_token_id=1))
    vae = AutoencoderKL(block_out_channels=(8, 8), norm_num_groups=4, sample_size=64,
                        down_block_types=("DownEncoderBlock2D", "DownEncoderBlock2D"),
                        up_block_types=("UpDecoderBlock2D", "UpDecoderBlock2D"))
    unet = UNet2DConditionModel(
        sample_size=32, in_channels=4, out_channels=4, cross_attention_dim=16,
        block_out_channels=(8, 16), norm_num_groups=4, attention_head_dim=2, layers_per_block=1,
        down_block_types=("DownBlock2D", "CrossAttnDownBlock2D"),
        up_block_types=("CrossAttnUpBlock2D", "UpBlock2D"),
    )
    scheduler = DDIMScheduler(steps_offset=1, clip_sample=False)
    pipeline = StableDiffusionPipeline(vae, text, tokenizer, unet, scheduler, None, None,
                                       requires_safety_checker=False)
    pipeline.save_pretrained(folder, safe_serialization=True)


if __name__ == "__main__":
    unittest.main()
