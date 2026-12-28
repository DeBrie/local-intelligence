"""Exercise the installed server using the official client and real ONNX weights."""
import asyncio
import secrets
from pathlib import Path

from aiohttp.test_utils import TestServer
from openai import AsyncOpenAI, BadRequestError, AuthenticationError
from local_intelligence_sdk.server import create_app

ROOT = Path(__file__).resolve().parents[2] / "dist/parity"


async def main():
    token = secrets.token_hex(24)
    chat = ROOT / "defaults/smollm2-135m-instruct-int8"
    app = create_app(token, chat if chat.is_dir() else ROOT / "chat", ROOT / "language/minilm", ROOT / "defaults")
    async with TestServer(app) as server:
        url = str(server.make_url("/v1/"))
        async with AsyncOpenAI(base_url=url, api_key="wrong") as invalid:
            try:
                await invalid.models.list()
                raise AssertionError("Invalid key accepted")
            except AuthenticationError:
                pass
        async with AsyncOpenAI(base_url=url, api_key=token, max_retries=0) as client:
            assert {m.id for m in (await client.models.list()).data} == {
                "local-chat", "local-embed", "local-asr", "local-speech"
            }
            audio = await client.audio.speech.create(model="local-speech", voice="af_heart",
                                                     input="Please open the front door.", response_format="wav")
            assert audio.content.startswith(b"RIFF")
            transcript = await client.audio.transcriptions.create(model="local-asr",
                file=("door.wav", audio.content, "audio/wav"))
            assert "FRONT DOOR" in transcript.text.upper()
            inputs = ["A cat is looking out of the window.", "Train station"]
            for opts in [{}, {"encoding_format": "float"}]:
                rows = (await client.embeddings.create(model="local-embed", input=inputs, **opts)).data
                assert len(rows) == 2 and len(rows[0].embedding) == 384
                assert abs(rows[0].embedding[0] - 0.1158344) < 0.02
            req = dict(model="local-chat", messages=[
                {"role": "user", "content": "What is the capital of France?"}
            ], max_completion_tokens=7, temperature=0)
            result = await client.chat.completions.create(**req)
            answer = result.choices[0].message.content
            assert "Paris" in answer and result.usage.completion_tokens == 7
            stream = await client.chat.completions.create(**req, stream=True,
                                                         stream_options={"include_usage": True})
            events = [chunk async for chunk in stream]
            assert "".join(e.choices[0].delta.content or "" for e in events[:-1]) == answer
            assert events[-1].usage == result.usage and events[-2].choices[0].finish_reason == "length"
            raw = dict(model="local-chat", prompt="The capital of France is", max_tokens=6)
            simple = await client.completions.create(**raw)
            assert simple.object == "text_completion" and simple.choices[0].text
            assert simple.usage.prompt_tokens < result.usage.prompt_tokens
            chunks = await client.completions.create(**raw, stream=True,
                                                      stream_options={"include_usage": True})
            pieces = [chunk async for chunk in chunks]
            assert "".join(c.choices[0].text for c in pieces[:-1]) == simple.choices[0].text
            assert pieces[-1].usage == simple.usage
            assert pieces[-2].choices[0].finish_reason == simple.choices[0].finish_reason
            for invalid in [{"prompt": ""}, {"prompt": ["one", "two"]}, {"modelPath": "anything"}]:
                try:
                    await client.completions.create(**raw, extra_body=invalid)
                    raise AssertionError("Invalid legacy request accepted")
                except BadRequestError:
                    pass
            req["messages"] += [{"role": "assistant", "content": answer}, {"role": "user", "content": "Why?"}]
            assert (await client.chat.completions.create(**req)).usage.prompt_tokens > result.usage.prompt_tokens
            for extra in [{"modelPath": "/anything"}, {"max_tokens": 10}, {"n": 2},
                          {"n": True}, {"temperature": False}, {"stream_options": {}}]:
                try:
                    await client.chat.completions.create(**req, extra_body=extra)
                    raise AssertionError("Invalid options accepted")
                except BadRequestError:
                    pass
    print("Local server passed authentication, chat, streaming, usage, audio and embedding checks")


if __name__ == "__main__":
    asyncio.run(main())
