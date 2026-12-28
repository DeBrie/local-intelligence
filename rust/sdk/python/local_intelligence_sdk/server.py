"""Local inference with preinstalled models. Loopback by default."""
import argparse
import asyncio
import base64
import concurrent.futures
import hmac
import ipaddress
import json
import os
from pathlib import Path
import struct
import ssl
import tempfile
import time
import uuid

from aiohttp import web

from . import execute, stream


def failure(message, status=400):
    kind = {401: "authentication_error", 500: "server_error", 429: "rate_limit_error"}
    return web.json_response({"error": {"message": message,
                              "type": kind.get(status, "invalid_request_error"),
                              "code": None, "param": None}}, status=status)


def generation_options(body, legacy):
    allowed = {"model", "stream", "stream_options", "temperature", "max_tokens", "n"}
    allowed |= {"prompt"} if legacy else {"messages", "max_completion_tokens"}
    limit = body.get("max_completion_tokens", body.get("max_tokens", 128))
    if (body.keys() - allowed
            or type(body.get("temperature", 0)) not in (int, float) or body.get("temperature", 0) != 0
            or type(body.get("n", 1)) is not int or body.get("n", 1) != 1
            or type(body.get("stream", False)) is not bool
            or type(limit) is not int or not 1 <= limit <= 4096
            or ("max_tokens" in body and "max_completion_tokens" in body)):
        raise ValueError
    opts = body.get("stream_options", {})
    if (not isinstance(opts, dict) or opts.keys() - {"include_usage"}
            or type(opts.get("include_usage", False)) is not bool
            or ("stream_options" in body and not body.get("stream"))):
        raise ValueError
    return limit


def text_request(body, legacy):
    if legacy:
        prompt = body.get("prompt")
        if not isinstance(prompt, str) or not prompt.strip() or len(prompt.encode()) > 65536:
            raise ValueError
        return {"prompt": prompt}
    messages = body.get("messages")
    if (not isinstance(messages, list) or not 1 <= len(messages) <= 128
            or any(not isinstance(m, dict) or set(m) != {"role", "content"}
                   or not isinstance(m["content"], str) or not m["content"].strip()
                   or m["role"] not in ("system", "developer", "user", "assistant")
                   or (i and m["role"] in ("system", "developer"))
                   for i, m in enumerate(messages))
            or messages[-1]["role"] != "user"):
        raise ValueError
    return {"messages": messages}


def image_request(body):
    messages = body.get("messages")
    if (not isinstance(messages, list) or len(messages) != 1 or not isinstance(messages[0], dict)
            or set(messages[0]) != {"role", "content"} or messages[0]["role"] != "user"):
        raise ValueError
    parts = messages[0]["content"]
    if not isinstance(parts, list) or len(parts) != 2 or not all(isinstance(p, dict) for p in parts):
        raise ValueError
    text, image = parts if parts[0].get("type") == "text" else reversed(parts)
    if (set(text) != {"type", "text"} or text["type"] != "text"
            or set(image) != {"type", "image_url"} or image["type"] != "image_url"
            or not isinstance(image["image_url"], dict) or set(image["image_url"]) != {"url"}):
        raise ValueError
    uri = image["image_url"]["url"]
    if not isinstance(uri, str):
        raise ValueError
    header, _, encoded = uri.partition(",")
    if header not in ("data:image/jpeg;base64", "data:image/png;base64", "data:image/webp;base64"):
        raise ValueError
    return {"question": text["text"], "image": base64.b64decode(encoded, validate=True)}


def generate(body, legacy, paths, engines, emit):
    limit = generation_options(body, legacy)
    name = body["model"]
    if name == "local-vlm":
        return engines[name].complete(**image_request(body), max_tokens=limit, on_delta=emit)
    data = text_request(body, legacy)
    if name == "local-mlx":
        return engines[name].complete(**data, max_tokens=limit, on_delta=emit)
    payload = json.dumps({"op": "chat.completion", "modelPath": paths[name],
                          "maxTokens": limit, **data})
    return json.loads(stream(payload, emit) if emit else execute(payload))


async def completion(request, body, paths, engines, pool):
    legacy = request.path == "/v1/completions"
    meta = {"id": ("cmpl-" if legacy else "chatcmpl-") + uuid.uuid4().hex,
            "created": int(time.time()), "model": body["model"]}
    loop = asyncio.get_running_loop()

    async def run(callback):
        return await loop.run_in_executor(pool, generate, body, legacy, paths, engines, callback)

    if not body.get("stream"):
        result = await run(None)
        choice = {"index": 0, "finish_reason": result["finishReason"]}
        if legacy:
            choice.update(text=result["text"], logprobs=None)
        else:
            choice["message"] = {"role": "assistant", "content": result["text"]}
        kind = "text_completion" if legacy else "chat.completion"
        return web.json_response(dict(meta, object=kind, choices=[choice], usage=result["usage"]))

    response = web.StreamResponse(headers={"Content-Type": "text/event-stream",
                                            "Cache-Control": "no-store"})
    kind = "text_completion" if legacy else "chat.completion.chunk"

    async def send(data):
        await response.write(("data: " + json.dumps(data) + "\n\n").encode())

    async def chunk(delta, finish=None):
        if not response.prepared:
            await response.prepare(request)
            if not legacy:
                await chunk({"role": "assistant", "content": ""})
        choice = {"index": 0, "finish_reason": finish}
        if legacy:
            choice.update(text=delta.get("content", ""), logprobs=None)
        else:
            choice["delta"] = delta
        await send(dict(meta, object=kind, choices=[choice]))

    def emit(text):
        # Wait for the socket before decoding more tokens. Disconnect cancels generation.
        write = asyncio.run_coroutine_threadsafe(chunk({"content": text}), loop)
        try:
            write.result(timeout=30)
            return True
        except (ConnectionError, concurrent.futures.CancelledError, concurrent.futures.TimeoutError):
            write.cancel()
            return False

    try:
        result = await run(emit)
        await chunk({}, result["finishReason"])
        if body.get("stream_options", {}).get("include_usage"):
            await send(dict(meta, object=kind, choices=[], usage=result["usage"]))
    except Exception:
        if not response.prepared:
            raise
        await send({"error": {"message": "Generation interrupted", "type": "server_error"}})
    await response.write(b"data: [DONE]\n\n")
    return response


def embeddings(body, path):
    items = body.get("input")
    if isinstance(items, str):
        items = [items]
    fmt = body.get("encoding_format", "float")
    if (body.keys() - {"model", "input", "encoding_format", "dimensions"}
            or fmt not in ("float", "base64") or body.get("dimensions", 384) != 384
            or not isinstance(items, list) or not 1 <= len(items) <= 32
            or not all(isinstance(s, str) and s.strip() for s in items)):
        raise ValueError
    data = []
    for i, text in enumerate(items):
        vector = json.loads(execute(json.dumps({"op": "embed", "text": text, "modelPath": path})))
        if fmt == "base64":
            vector = base64.b64encode(struct.pack("<384f", *vector)).decode("ascii")
        data.append({"object": "embedding", "index": i, "embedding": vector})
    return {"object": "list", "model": body["model"], "data": data}


def speech(body, path):
    if (body.keys() - {"model", "voice", "input", "response_format", "speed"}
            or body.get("response_format") != "wav" or body.get("speed", 1) != 1
            or type(body.get("speed", 1)) not in (int, float)):
        raise ValueError
    with tempfile.TemporaryDirectory() as folder:
        wav = Path(folder) / "speech.wav"
        execute(json.dumps({"op": "speech", "modelPath": path, "outputPath": str(wav),
                            "voice": body.get("voice"), "text": body.get("input")}))
        return wav.read_bytes()


def transcribe(audio, path):
    with tempfile.TemporaryDirectory() as folder:
        wav = Path(folder) / "recording.wav"
        wav.write_bytes(audio)
        result = json.loads(execute(json.dumps({"op": "transcribe", "modelPath": path,
                                               "audioPath": str(wav)})))
        return result["text"]


async def transcription(request, path):
    if request.content_type != "multipart/form-data" or "Content-Encoding" in request.headers:
        return failure("Expected multipart WAV", 415)
    # Enforce a total bound, including multipart headers, before parsing any field.
    if not request.content_length or request.content_length > 8 * 1024 * 1024:
        return failure("Expected a content length up to 8 MiB", 413)
    form = await request.post()
    if (set(form) - {"file", "model", "language", "response_format"}
            or len(form) != len(set(form)) or form.get("model") != "local-asr"
            or form.get("language", "en") != "en" or form.get("response_format", "json") not in ("json", "text")
            or not isinstance(form.get("file"), web.FileField)):
        raise ValueError
    # Ignore the client filename. Do not retain an upload beyond this request.
    with form["file"].file as upload:
        audio = upload.read()
    text = await asyncio.to_thread(transcribe, audio, path)
    if form.get("response_format") == "text":
        return web.Response(text=text)
    return web.json_response({"text": text})


def create_app(api_key, chat_path=None, embed_path=None, voice_root=None, *,
               mlx_path=None, adapter_path=None, vlm_path=None, lan=None):
    if (not isinstance(api_key, str) or len(api_key) < 24 or not api_key.isascii()
            or not api_key.isprintable() or any(char.isspace() for char in api_key)):
        raise ValueError("Set LI_SERVER_KEY to a random ASCII token of at least 24 characters")
    paths = {}
    for name, folder, required in [
        ("local-chat", chat_path, "tokenizer.json"), ("local-embed", embed_path, "vocab.txt")
    ]:
        if folder:
            root = Path(folder).resolve()
            if not all((root / f).is_file() for f in (required, "model_quantized.onnx")):
                raise ValueError("Missing files for " + name)
            paths[name] = str(root)
    if voice_root:
        root = Path(voice_root).resolve()
        for name, folder, graph in [
            ("local-asr", "wav2vec2-base-960h-int8", "model_quantized.onnx"),
            ("local-speech", "kokoro-82m-v1-int8", "model.onnx")
        ]:
            if not (root / folder / graph).is_file():
                raise ValueError("Missing voice profile, run setup voice first")
            paths[name] = str(root / folder)
    if adapter_path and not mlx_path:
        raise ValueError("--adapter requires --mlx")
    if mlx_path:
        paths["local-mlx"] = str(Path(mlx_path).resolve(strict=True))
    if vlm_path:
        paths["local-vlm"] = str(Path(vlm_path).resolve(strict=True))
    if not paths:
        raise ValueError("Specify --chat, --mlx, --vlm, --embed or --voice-root")
    lock = asyncio.Lock()
    engines = {}
    # MLX generation streams are thread-local. Load and execute on the same thread.
    pool = concurrent.futures.ThreadPoolExecutor(max_workers=1, thread_name_prefix="li-chat")

    def load():
        if mlx_path:
            from .mlx import MLXLanguageModel
            engines["local-mlx"] = MLXLanguageModel(paths["local-mlx"], adapter=adapter_path)
        if vlm_path:
            from .visual import VisionLanguageModel
            engines["local-vlm"] = VisionLanguageModel(paths["local-vlm"])

    async def lifecycle(_):
        loop = asyncio.get_running_loop()
        try:
            await loop.run_in_executor(pool, load)
            yield
        finally:
            await loop.run_in_executor(pool, engines.clear)
            pool.shutdown()

    @web.middleware
    async def authorize(request, handler):
        if lan and (not request.secure or not request.remote
                    or ipaddress.ip_address(request.remote) not in lan.network):
            return failure("Forbidden", 403)
        auth = request.headers.get("Authorization", "")
        if ("Origin" in request.headers or not auth.isascii()
                or not hmac.compare_digest(auth, "Bearer " + api_key)):
            return failure("Unauthorized", 401)
        try:
            return await handler(request)
        except web.HTTPException as exc:
            return failure(exc.reason, exc.status)
        except (ValueError, RecursionError, UnicodeError):
            return failure("Invalid input, generation budget or model configuration")
        except ConnectionError:
            raise
        except Exception:
            return failure("Local inference failed", 500)

    async def models(_):
        return web.json_response({"object": "list", "data": [
            {"id": key, "object": "model", "created": 0, "owned_by": "local"} for key in paths
        ]})

    async def infer(request):
        if request.path == "/v1/audio/transcriptions":
            if "local-asr" not in paths:
                return failure("Transcription disabled", 404)
            if lock.locked():
                return failure("Busy, retry later", 429)
            async with lock:
                return await transcription(request, paths["local-asr"])
        if request.content_type != "application/json" or "Content-Encoding" in request.headers:
            return failure("Expected uncompressed JSON", 415)
        image_route = request.path == "/v1/chat/completions" and "local-vlm" in paths
        limit = 8 * 1024 * 1024 if image_route else 256 * 1024
        if not request.content_length or request.content_length > limit:
            return failure("Missing or excessive content length", 413)
        body = await request.json()
        name = body.get("model") if isinstance(body, dict) else None
        allowed = {"/v1/chat/completions": ("local-chat", "local-mlx", "local-vlm"),
                   "/v1/completions": ("local-chat", "local-mlx"),
                   "/v1/embeddings": ("local-embed",),
                   "/v1/audio/speech": ("local-speech",)}[request.path]
        if name not in allowed or name not in paths:
            return failure("Unknown model for endpoint", 404)
        if name != "local-vlm" and request.content_length > 256 * 1024:
            return failure("Excessive content length", 413)
        if lock.locked():
            return failure("Busy, retry later", 429)
        async with lock:
            if name in ("local-chat", "local-mlx", "local-vlm"):
                return await completion(request, body, paths, engines, pool)
            if name == "local-speech":
                data = await asyncio.to_thread(speech, body, paths[name])
                return web.Response(body=data, content_type="audio/wav")
            return web.json_response(await asyncio.to_thread(embeddings, body, paths[name]))

    app = web.Application(middlewares=[authorize], client_max_size=8 * 1024 * 1024)
    app.cleanup_ctx.append(lifecycle)
    app.router.add_get("/v1/models", models)
    app.router.add_post("/v1/chat/completions", infer)
    app.router.add_post("/v1/completions", infer)
    app.router.add_post("/v1/embeddings", infer)
    app.router.add_post("/v1/audio/transcriptions", infer)
    app.router.add_post("/v1/audio/speech", infer)
    return app


def listener(lan, cert, key, discover, port):
    """Reject public addresses, wildcards and incomplete TLS configurations."""
    if not 1 <= port <= 65535:
        raise ValueError("Expected a port from 1 to 65535")
    if lan is None:
        if cert or key or discover:
            raise ValueError("TLS and discovery require an explicit --lan address/prefix")
        return None, None
    if not cert or not key:
        raise ValueError("--lan requires both --tls-cert and --tls-key")
    interface = ipaddress.IPv4Interface(lan)
    private = ("10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16")
    if (not any(interface.network.subnet_of(ipaddress.ip_network(n)) for n in private)
            or interface.ip in (interface.network.network_address, interface.network.broadcast_address)):
        raise ValueError("Use a private IPv4 host address with its trusted subnet prefix")
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.minimum_version = ssl.TLSVersion.TLSv1_2
    context.load_cert_chain(cert, key)
    return interface, context


def advertise(interface, port):
    """Advertise only the endpoint on the selected interface. Never publish secrets."""
    from zeroconf import IPVersion, ServiceInfo
    from zeroconf.asyncio import AsyncZeroconf

    async def lifetime(_):
        name = "local-intelligence-" + uuid.uuid4().hex[:12]
        service = "_local-ai._tcp.local."
        info = ServiceInfo(service, f"{name}.{service}", port=port, server=f"{name}.local.",
                           addresses=[interface.ip.packed], properties={"path": "/v1", "tls": "1"})
        zc = AsyncZeroconf(interfaces=[str(interface.ip)], ip_version=IPVersion.V4Only)
        try:
            announcement = await zc.async_register_service(info)
            try:
                await announcement
                yield
            finally:
                goodbye = await zc.async_unregister_service(info)
                await goodbye
        finally:
            await zc.async_close()
    return lifetime


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--chat", type=Path)
    parser.add_argument("--embed", type=Path)
    parser.add_argument("--voice-root", type=Path)
    parser.add_argument("--mlx", type=Path, help="Local Apple silicon MLX-LM model")
    parser.add_argument("--adapter", type=Path, help="Local MLX-LM LoRA adapter")
    parser.add_argument("--vlm", type=Path, help="Local Idefics3 model for inline image chat")
    parser.add_argument("--lan", help="Bind one trusted private IPv4 interface, e.g. 192.168.1.8/24")
    parser.add_argument("--tls-cert", type=Path)
    parser.add_argument("--tls-key", type=Path)
    parser.add_argument("--discover", action="store_true", help="Advertise the TLS endpoint via mDNS")
    parser.add_argument("--port", type=int, default=8080)
    args = parser.parse_args()
    try:
        lan, tls = listener(args.lan, args.tls_cert, args.tls_key, args.discover, args.port)
        app = create_app(os.getenv("LI_SERVER_KEY"), args.chat, args.embed, args.voice_root,
                         mlx_path=args.mlx, adapter_path=args.adapter, vlm_path=args.vlm, lan=lan)
        if args.discover:
            app.cleanup_ctx.append(advertise(lan, args.port))
    except (ValueError, OSError, ImportError) as exc:
        parser.error(str(exc))
    web.run_app(app, host=str(lan.ip) if lan else "127.0.0.1", port=args.port,
                ssl_context=tls, access_log=None)


if __name__ == "__main__":
    main()
