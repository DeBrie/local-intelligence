"""Run identical local operations in independently loaded SDKs on this host."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

root = Path(__file__).resolve().parents[3]
out = Path(os.environ.get("CARGO_TARGET_DIR", root / "rust/target")).resolve() / "debug"
sys.path.insert(0, str(out))
import local_intelligence_sdk as sdk

commands = {
    "node": ["node", "-e", """
const sdk = require('./local_intelligence_sdk.node');
for (const line of require('fs').readFileSync(0,'utf8').trim().split('\\n'))
  if (JSON.parse(line).modelPath) {
    const assert = require('node:assert/strict');
    let deltas = '';
    const out = sdk.stream(line, part => { deltas += part; return true; });
    assert.equal(JSON.parse(out).answer, deltas);
    assert.throws(() => sdk.stream(line, () => false), /cancelled/);
    console.log(out);
  } else console.log(sdk.execute(line));
"""]
}
if "--sdks" in sys.argv:
    commands.update({
        "typescript": ["node", str(root / "sdks/dist/typescript.js")],
        "cpp": [str(out / "sdk-tests/cpp-smoke")],
        "csharp": ["dotnet", str(root / "sdks/tests/dotnet/bin/Debug/net10.0/Smoke.dll")],
    })
if "--mobile" in sys.argv:
    commands.update({
        "swift": [str(out / "swift-smoke")],
        "kotlin": ["kotlin", "-J-Djna.library.path=" + str(out), "-cp",
                   str(out / "kotlin-smoke.jar") + os.pathsep + os.environ["JNA_JAR"], "StreamKt" if os.environ.get("LI_CHAT_MODEL") else "SmokeKt"],
    })

with tempfile.TemporaryDirectory() as work:
    shared = dict(databasePath=str(Path(work) / "shared.db"), modelId="test", embeddingDimensions=2)
    def call(op, **kwargs):
        return json.dumps(dict(op=op, **kwargs))
    def python(request):
        return json.loads(sdk.execute(request))
    # Write through Python. Every other SDK must be able to reopen this database.
    python(call("vector.upsert", **shared, entries=[dict(id="note", embedding=[0, 1])]))
    python(call("rag.index", **shared, id="guide", text="The reset button is green."))
    questions = [
        call("tokenize", vocabPath=str(root / "rust/tokenizer/fixtures/vocab.txt"), text="🌱 Playing", maxLength=6),
        call("vector.search", **shared, embedding=[0, 1]),
        call("rag.answer", **shared, question="What color is the reset button?"),
        call("rag.answer", **shared, question="Airplanes?"),
    ]
    if os.environ.get("ORT_DYLIB_PATH"):
        models = str(root / "dist/benchmarks")
        questions += [
            call("sentiment", modelRoot=models, text="I love this film!"),
            call("unload"),
            call("sentiment", modelRoot=models, text="I hate this film!"),
            call("pii", modelRoot=models, text="🌱 My name is John Smith and I live in London."),
        ]
    answers = list(map(python, questions))
    assert answers[0]["tokenToCharStart"][2:4] == [3, 3]
    assert answers[1][0]["id"] == "note"
    assert answers[2]["sources"][0]["id"] == "guide" and "green" in answers[2]["answer"]
    assert answers[3]["status"] == "no_match"
    if len(answers) > 4:
        assert answers[4]["label"] == "positive" and answers[5] is True
        assert answers[6]["label"] == "negative" and answers[7][0]["startIndex"] == 14
    for req in [call("model.list"), call("model.status", modelRoot=work, modelId="chat")]:
        questions.append(req)
        answers.append(python(req))
    assert sdk.models("list") == answers[-2]
    assert sdk.models("status", "chat", work) == answers[-1]
    assert answers[-1]["state"] == "missing"
    if os.environ.get("LI_CHAT_MODEL"):
        request = call("rag.answer", **shared, question="What color is the reset button?",
                       modelPath=os.environ["LI_CHAT_MODEL"], maxTokens=32)
        parts = []
        answer = json.loads(sdk.stream(request, lambda piece: parts.append(piece) is None))
        assert answer["sources"][0]["id"] == "guide" and answer["answer"]
        assert "".join(parts) == answer["answer"]
        try:
            sdk.stream(request, lambda _: False)
        except ValueError as exc:
            assert "cancelled" in str(exc)
        else:
            raise AssertionError("Cancellation did not stop generation")
        questions.append(request)
        answers.append(answer)
    for language, command in commands.items():
        result = subprocess.run(command, input="\n".join(questions)+"\n", text=True,
                                stdout=subprocess.PIPE, check=True, cwd=out)
        actual = [json.loads(line) for line in result.stdout.splitlines()]
        assert answers == actual, (language, actual)
        print(f"{language} matched Python on {len(questions)} requests")
