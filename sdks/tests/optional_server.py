"""Checks for opt-in MLX-LM, LoRA, VLM and TLS discovery. No model downloads or LAN broadcasts."""
import asyncio
import base64
import ipaddress
import json
import os
from pathlib import Path
import secrets
import socket
import ssl
import tempfile
import unittest
from unittest.mock import AsyncMock, patch

import aiohttp
from aiohttp.test_utils import TestServer
from openai import AsyncOpenAI, BadRequestError

from local_intelligence_sdk.server import advertise, create_app, image_request, listener

ROOT = Path(__file__).resolve().parents[2] / "dist/parity"
TOKEN = secrets.token_hex(24)
MLX = os.getenv("LI_MLX_MODEL")
VLM = os.getenv("LI_VLM_MODEL")


def adapter(root):
    """One rank-one projection on SmolLM2-135M's final attention layer."""
    import mlx.core as mx
    config = {"num_layers": 1, "fine_tune_type": "lora",
              "lora_parameters": {"rank": 1, "dropout": 0, "scale": 1, "keys": ["self_attn.q_proj"]}}
    (root / "adapter_config.json").write_text(json.dumps(config))
    name = "model.layers.29.self_attn.q_proj."
    mx.save_safetensors(str(root / "adapters.safetensors"), {
        name + "lora_a": mx.ones((576, 1)) * 0.001, name + "lora_b": mx.ones((1, 576)) * 0.001
    })


def image(uri):
    return [{"role": "user", "content": [
        {"type": "image_url", "image_url": {"url": uri}},
        {"type": "text", "text": "What animal is in this image?"},
    ]}]


class Validation(unittest.TestCase):
    def test_local_images_only(self):
        for uri in ("https://example.com/pic", "file:///bad", "data:image/svg+xml;base64,AA==",
                    "data:image/png;base64,!!bad", None):
            with self.assertRaises(ValueError):
                image_request({"messages": image(uri)})

    def test_no_implicit_exposure(self):
        self.assertEqual(listener(None, None, None, False, 8080), (None, None))
        with self.assertRaises(ValueError):
            listener(None, None, None, True, 8080)
        with self.assertRaises(ValueError):
            listener("192.168.1.10/24", None, None, False, 8080)
        for ip in ("0.0.0.0/0", "127.0.0.1/8", "192.168.1.0/24", "10.0.0.1/1",
                   "8.8.8.8/24", "::", "192.168.1.4"):
            with self.assertRaises(ValueError):
                listener(ip, "cert", "key", True, 8080)
        with self.assertRaises(ValueError):
            create_app(TOKEN, adapter_path="no-model")

    @unittest.skipUnless(MLX, "requires LI_MLX_MODEL")
    @patch.object(socket.socket, "connect", side_effect=AssertionError("unexpected network"))
    def test_adapter_switch(self, _):
        from local_intelligence_sdk.mlx import MLXLanguageModel
        import mlx.core as mx
        model = MLXLanguageModel(MLX)
        request = dict(messages=[{"role": "user", "content": "What is the capital of France?"}],
                       max_tokens=12)
        baseline = model.complete(**request)
        self.assertIn("Paris", baseline["text"])
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder)
            adapter(path)
            model.set_adapter(path)
            self.assertEqual(model.adapter, path.resolve())
            self.assertAlmostEqual(model._model.layers[-1].self_attn.q_proj.lora_b[0, 0].item(), .001)
            parts = []
            result = model.complete(**request, on_delta=parts.append)
            self.assertEqual("".join(parts), result["text"])
            with self.assertRaisesRegex(ValueError, "cancelled"):
                model.complete(**request, on_delta=lambda _: False)
            mx.save_safetensors(str(path / "adapters.safetensors"), {"unexpected": mx.zeros((1,))})
            with self.assertRaisesRegex(ValueError, "LoRA tensors"):
                model.set_adapter(path)
            self.assertEqual(model.complete(**request), result)
            model.set_adapter(None)
            self.assertIsNone(model.adapter)
            self.assertEqual(model.complete(**request), baseline)


class Integration(unittest.IsolatedAsyncioTestCase):
    async def test_discovery_scope_and_cleanup(self):
        iface = ipaddress.IPv4Interface("192.168.2.10/24")
        with patch("zeroconf.asyncio.AsyncZeroconf") as factory:
            zc = factory.return_value = AsyncMock()
            for action in (zc.async_register_service, zc.async_unregister_service):
                action.return_value = asyncio.get_running_loop().create_future()
                action.return_value.set_result(None)
            lifecycle = advertise(iface, 9443)(None)
            await lifecycle.__anext__()
            self.assertEqual(factory.call_args.kwargs["interfaces"], ["192.168.2.10"])
            record = zc.async_register_service.call_args.args[0]
            self.assertEqual(record.port, 9443)
            self.assertEqual(record.addresses, [iface.ip.packed])
            self.assertEqual(record.properties, {b"path": b"/v1", b"tls": b"1"})
            await lifecycle.aclose()
            zc.async_unregister_service.assert_awaited_once_with(record)
            zc.async_close.assert_awaited_once()

    async def test_tls(self):
        import trustme
        ca = trustme.CA()
        cert = ca.issue_cert("127.0.0.1")
        client_context = ssl.create_default_context()
        ca.configure_trust(client_context)
        with cert.cert_chain_pems[0].tempfile() as chain, cert.private_key_pem.tempfile() as key:
            lan, context = listener("192.168.2.10/24", chain, key, False, 9443)
        # Exercise the TLS path on loopback only. Simulate a matching and a foreign client.
        for network, status in ((ipaddress.IPv4Interface("127.0.0.1/8"), 200), (lan, 403)):
            with tempfile.TemporaryDirectory() as folder:
                for file in ("tokenizer.json", "model_quantized.onnx"):
                    (Path(folder) / file).touch()
                server = TestServer(create_app(TOKEN, chat_path=folder, lan=network))
                await server.start_server(ssl=context)
                try:
                    async with aiohttp.ClientSession() as client:
                        async with client.get(server.make_url("/v1/models"), ssl=client_context,
                                              headers={"Authorization": f"Bearer {TOKEN}"}) as response:
                            self.assertEqual(response.status, status)
                finally:
                    await server.close()

    @unittest.skipUnless(MLX or VLM, "set LI_MLX_MODEL or LI_VLM_MODEL")
    async def test_models(self):
        with tempfile.TemporaryDirectory() as folder:
            if MLX:
                adapter(Path(folder))
            app = create_app(TOKEN, mlx_path=MLX, adapter_path=folder if MLX else None, vlm_path=VLM)
            async with TestServer(app) as server, AsyncOpenAI(
                    base_url=str(server.make_url("/v1/")), api_key=TOKEN, max_retries=0) as client:
                rows = {m.id for m in (await client.models.list()).data}
                if MLX:
                    self.assertIn("local-mlx", rows)
                    req = dict(model="local-mlx", max_tokens=12, messages=[
                        {"role": "user", "content": "What is the capital of France?"}])
                    await self.compare(client, req, "Paris")
                    result = await client.completions.create(
                        model="local-mlx", prompt="The capital of France is", max_tokens=6)
                    self.assertTrue(result.choices[0].text)
                    with self.assertRaises(BadRequestError):
                        await client.chat.completions.create(**req, extra_body={"adapter_path": "other"})
                if VLM:
                    self.assertIn("local-vlm", rows)
                    photo = base64.b64encode((ROOT / "vision/dog.jpg").read_bytes()).decode("ascii")
                    req = dict(model="local-vlm", max_tokens=24,
                               messages=image("data:image/jpeg;base64," + photo))
                    await self.compare(client, req, "dog")
                    for url in ("https://example.com/not-allowed", "data:image/png;base64,AAAA"):
                        with self.assertRaises(BadRequestError):
                            await client.chat.completions.create(model="local-vlm", messages=image(url))

    async def compare(self, client, req, expected):
        result = await client.chat.completions.create(**req)
        answer = result.choices[0].message.content
        self.assertIn(expected.lower(), answer.lower())
        stream = await client.chat.completions.create(**req, stream=True,
                                                      stream_options={"include_usage": True})
        events = [chunk async for chunk in stream]
        self.assertEqual("".join(c.choices[0].delta.content or "" for c in events[:-1]), answer)
        self.assertEqual(events[-1].usage, result.usage)


if __name__ == "__main__":
    unittest.main()
