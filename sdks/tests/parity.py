"""Run one ordered request corpus on real SDK clients and validate against Rust."""
import argparse
import array
import io
import json
import math
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile
import wave
from difflib import SequenceMatcher

ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / 'dist/parity'
MODELS = ROOT / 'sdks/models'
OUT = Path(os.environ.get('CARGO_TARGET_DIR', ROOT / 'rust/target')).resolve() / 'debug'
HOST = ['rust', 'python', 'typescript', 'cpp', 'csharp']
ANDROID = ['kotlin', 'java', 'react-native']
ALL = HOST + ANDROID + ['swift']
ADB = shutil.which('adb') or str(Path(os.environ.get('ANDROID_HOME', '')) / 'platform-tools/adb')
PACKAGE = 'com.localintelligence.test'
RN = 'com.playground.benchmark'
BERT = [line.split()[1] for line in (MODELS / 'bert.sha256').read_text().splitlines()]
DEFAULTS = json.loads((ROOT / 'rust/sdk/src/defaults.json').read_text())


def cases(speech='int8'):
    index = dict(modelId='test', embeddingDimensions=2)
    items = []

    def add(op, **fields):
        items.append(dict(request=dict(op=op, **fields), expected={}))

    add('device')
    add('acceleration.providers')
    add('acceleration.probe', acceleration='cpu', modelPath='language/minilm/model_quantized.onnx')
    add('document.extract', filePath='vocab.txt', redactPII=False)
    add('document.fields', fields=['Total', 'Tax'], reviewedPages=['', '🌱\nTotal: £25'])
    hybrid = dict(modelPath='language/minilm', rerank=True)
    add('document.ingest', id='rail', tableName='rail', hybrid=hybrid,
        reviewedPages=['The ticket office closes at six.', 'Bicycles travel free on weekend trains.'])
    add('rag.retrieve', tableName='rail', hybrid=hybrid,
        question='Can I bring my bike at no charge on Saturdays?')
    items[-1]['expected']['page'] = 2
    add('rag.retrieve', tableName='rail', hybrid=hybrid, question='Do children travel free?')
    items[-1]['expected']['noMatch'] = True
    add('model.list')
    add('model.compatibility', maxDownloadBytes=200000000)
    add('model.prepare', profile='documents', mode='plan')
    add('model.status', modelId='chat', modelRoot='uninstalled')
    add('tokenize', text='🌱 Playing', maxLength=6, vocabPath='vocab.txt')
    add('sentiment', text='I love this film!', modelRoot='benchmarks')
    add('pii', text='🌱 My name is John Smith and I live in London.', modelRoot='benchmarks')
    add('pii.redact', text='🌱 https://example.test/ABC {"employee_id":"AB-0789"}',
        minConfidence=1.0, modelRoot='benchmarks')
    add('pii.redact', text='Case ID: X-45 Z', redactFields=['case id'],
        minConfidence=1.0, piiProtection='standard', modelRoot='benchmarks')
    items[-1]['expected']['fields'] = True
    add('pii.redact', text='The service agreement expires on 30 June 2027. Case ZX-42.',
        piiProtection='contract', redactTerms=['ZX-42'], modelRoot='benchmarks')
    items[-1]['expected']['contract'] = True
    add('unload')
    add('vector.upsert', **index, entries=[dict(id='note', embedding=[0, 1], text='Green')])
    add('vector.search', **index, embedding=[0, 1])
    add('vector.get', **index, id='note')
    add('vector.stats', **index)
    add('vector.remove', **index, id='note')
    add('vector.clear', **index)
    add('rag.index', id='guide', text='The reset button is green.')
    add('rag.answer', answerMode='strict', question='What is the reset button?')
    items[-1]['expected'] = dict(status='ok', reason='supported')
    add('rag.answer', answerMode='strict', question='What is the reset button price?')
    items[-1]['expected'] = dict(status='no_match', reason='insufficient_evidence')
    add('rag.retrieve', question='What color is the reset button?')
    add('rag.answer', question='What color is the reset button?')
    items[-1]["expected"]["status"] = "ok"
    add('rag.answer', question='What color is the reset button?', modelPath='chat', maxTokens=8)
    items[-1]['expected'] = dict(status='ok', generated=True)
    add('unload')
    add('rag.remove', id='guide')
    add('rag.answer', question='What color is the reset button?')
    items[-1]["expected"]["status"] = "no_match"
    for profile in ['language', 'vision', 'audio', 'chat']:
        items.extend(json.loads((MODELS / profile / 'cases.json').read_text()))
        if profile == 'audio':
            case = next(c for c in items if c['request']['op'] == 'speech')
            if speech == 'mms-evaluation':
                print('MMS-TTS English is for non-commercial evaluation only (CC BY-NC 4.0).', flush=True)
                case['request'].pop('voice')
                case['request']['modelPath'] = 'audio/tts'
                case['expected']['sampleRate'] = 16000
            else:
                case['request']['modelPath'] = f'audio/kokoro-82m-v1-{speech}'
            # Decode each client's own synthesis, including its on-device file handling.
            add('transcribe', modelPath='audio/asr', audioPath='generated.wav')
            items[-1]['expected'] = dict(contains='FRONT DOOR', minSegments=3, maxEnd=5, synthesized=True)
        if profile in ('language', 'chat'):
            add('unload')
    country = dict(type='object', properties={'country': dict(type='string', enum=['France','Germany','Italy'])},
                   required=['country'])
    add('chat.completion', modelPath='chat', maxTokens=7,
        messages=[dict(role='user', content='What is the capital of France?')])
    add('chat.structured', modelPath='chat', schema=country,
        prompt='Paris is in France. What country is Paris in?', maxTokens=32)
    add('chat.tools', modelPath='chat', toolChoice='required', prompt='Look up the weather in Paris.',
        tools=[dict(name='weather', parameters=dict(type='object', properties={
            'city': dict(type='string', enum=['Paris'])}, required=['city']))], maxTokens=32)
    prompt = 'When is the next train?'
    for ambiguous in (False, True):
        # The second catalog deliberately ties. Never pick a handler by its array position.
        options = [("train", prompt), ("refund", prompt if ambiguous else "I want a refund")]
        add("chat.tools", prompt=prompt, toolRouting={"modelPath": "language/minilm"},
            tools=[dict(name=name, description=description, parameters=dict(type="object", properties={}))
                   for name, description in options])
        items[-1]["expected"]["routed"] = None if ambiguous else dict(name="train", arguments={})
    required = set("""
        acceleration.providers acceleration.probe document.extract document.fields document.ingest chat.completion chat.structured chat.tools
        device model.list model.compatibility model.prepare model.status tokenize sentiment pii pii.redact unload vector.upsert vector.search vector.get
        vector.stats vector.remove vector.clear rag.index rag.retrieve rag.answer rag.remove
        vision.detect vision.classify ocr speech transcribe embed translate chat
    """.split())
    missing = required - {case['request']['op'] for case in items}
    if missing:
        raise ValueError(f'Incomplete parity corpus, missing {sorted(missing)}')
    return items


def requests(items, base, run, work, defaults=False):
    result = []
    for case in items:
        req = case['request'].copy()
        if defaults and 'modelPath' in req and (req['op'] in DEFAULTS or req['op'] in ('rag.answer', 'chat.structured', 'chat.tools', 'chat.completion')):
            del req['modelPath']
            req['modelRoot'] = 'defaults'
        for key in ('modelPath', 'audioPath', 'imagePath', 'vocabPath', 'modelRoot'):
            if key in req:
                req[key] = str(base / req[key])
        for group in ('hybrid', 'toolRouting'):
            if group in req:
                req[group] = dict(req[group], modelPath=str(base / req[group]['modelPath']))
        if 'filePath' in req:
            req['filePath'] = str((ROOT / 'rust/tokenizer/fixtures' if base == DATA else base) / req['filePath'])
        if base == DATA:
            if req['op'] in ('pii', 'pii.redact', 'sentiment'):
                req['modelRoot'] = str(ROOT / 'dist/benchmarks')
            if 'vocabPath' in req:
                req['vocabPath'] = str(ROOT / 'rust/tokenizer/fixtures/vocab.txt')
        if req['op'].startswith(('rag.', 'vector.')) or req['op'] == 'document.ingest':
            req['databasePath'] = str(work / (run + '.db'))
        if case['expected'].get('synthesized'):
            req['audioPath'] = str(work / (run + '.wav'))
        if req['op'] == 'speech':
            req['outputPath'] = str(work / (run + '.wav'))
        result.append(req)
    return result


def jsonl(lines):
    return ''.join(json.dumps(line, ensure_ascii=False, separators=(',', ':')) + '\n' for line in lines)


def require(condition, detail):
    if not condition:
        raise ValueError(detail)


def bounds(box):
    for k in ('x', 'y', 'width', 'height'):
        require(0 <= box[k] <= 1, 'unnormalized bounds')
    for start, size in [('x', 'width'), ('y', 'height')]:
        require(box[size] > 0 and box[start] + box[size] <= 1.00001, 'invalid rectangle')


def check(op, value, expected, ref, audio, metrics):
    # Golden checks are independent of cross-language comparisons.
    if op == 'device':
        metrics['device'] = value
        require(value['cpuThreads'] > 0 and value['platform'] and value['architecture'], 'no CPU details')
    elif op == 'acceleration.providers':
        require(isinstance(value, list) and value[-1] == 'cpu', 'missing CPU fallback')
    elif op == 'acceleration.probe':
        require(value == {'provider': 'cpu'}, 'CPU probe failed')
    elif op == 'document.extract':
        require(value == ref and value['pages'][0].startswith('[PAD]') and not value['redactions'], 'bad text extraction')
    elif op == 'document.fields':
        citation = dict(page=2, quote='Total: £25', startIndex=3, endIndex=13)
        require(value == ref == dict(redactions=0, fields=[
            dict(label='Total', status='found', value='£25', citations=[citation]),
            dict(label='Tax', status='missing', value=None, citations=[])]), 'wrong field evidence')
    elif op == 'document.ingest':
        require(value == dict(id='rail', pages=2, chunks=2, redactions=0), 'wrong document import')
    elif op == 'chat.structured':
        require(value == ref and value['country'] in ('France','Germany','Italy'), 'invalid structured result')
    elif op == 'chat.tools':
        want = expected.get('routed', dict(name='weather', arguments={'city':'Paris'}))
        require(value == want, 'wrong tool choice or arguments')
    elif op == 'pii.redact' and expected.get('fields'):
        require(value == ref == dict(redactedText='Case ID: [REDACTED]', redactions=1),
                'configured field values must be masked')
    elif op == 'pii.redact' and expected.get('contract'):
        require(value == ref and '30 June 2027' in value['redactedText'] and
                'ZX-42' not in value['redactedText'] and '[REDACTED]' in value['redactedText'],
                'contract masking removed the expiry or exposed a private term')
    elif op == 'pii.redact':
        require(value == {'redactedText': '🌱 [REDACTED] {"employee_id":"[REDACTED]"}', 'redactions': 2},
                'incorrect safe redaction')
    elif op == 'model.compatibility':
        require('cpu' in value['backends']['onnx'], 'ONNX runtime not discoverable')
        require(value['recommendedChat'] == DEFAULTS['chat'], 'wrong chat under download budget')
        require(value['models'] == ref['models'], 'different catalog eligibility')
        require(any(m['reason'] == 'download-budget' for m in value['models']), 'ignored budget')
    elif op == 'model.list':
        require(value == ref and all(any(m['id'] == mid and m['isDefault'] for m in value)
                                     for mid in DEFAULTS.values()), 'catalog differs across clients')
    elif op == 'model.prepare':
        require(value == ref and [m['operation'] for m in value] == ['ocr', 'pii', 'embed'],
                'document profile differs across clients')
    elif op == 'model.status':
        require(value['id'] == DEFAULTS['chat'] and value['state'] == 'missing' and
                not value['loaded'] and not value['verified'], 'unexpected model state')
    elif op == 'tokenize':
        require(value == ref and value['tokenToCharStart'][2:4] == [3, 3], 'incorrect UTF-16 offsets')
    elif op == 'sentiment':
        require(value['label'] == ref['label'] == 'positive' and value['confidence'] > .8, 'wrong sentiment')
    elif op == 'pii':
        spans = lambda xs: [(s['type'], s['startIndex'], s['endIndex']) for s in xs]
        require(spans(value) == spans(ref) and value[0]['startIndex'] == 14, 'different PII spans')
    elif op == 'vector.get':
        require(value['id'] == 'note' and value['embedding'] == [0, 1], 'wrong vector')
    elif op == 'vector.stats':
        require(value['totalEntries'] == 1 and value['embeddingDimensions'] == 2, 'wrong index stats')
    elif op == 'vector.search':
        require(value[0]['id'] == 'note' and value[0]['similarity'] > .99, 'wrong neighbor')
    elif op == 'rag.retrieve' and expected.get('noMatch'):
        require(value == [], 'unrelated hybrid query matched')
    elif op == 'rag.retrieve' and expected.get('page'):
        require(len(value) == 1 and value[0]['id'] == 'rail' and value[0]['metadata']['page'] == expected['page']
                and value[0]['text'] == ref[0]['text'], 'missing hybrid page evidence')
    elif op == 'rag.retrieve':
        require(value[0]['id'] == 'guide' and value == ref, 'wrong passage')
    elif op == 'rag.answer':
        require(value == ref and value['status'] == expected['status'], 'wrong answer status')
        if 'reason' in expected:
            require(value['grounding']['reason'] == expected['reason'], 'wrong strict answer reason')
        if expected.get('generated'):
            require('green' in value['answer'].lower() and value['sources'][0]['id'] == 'guide', 'empty generated answer')
        elif value['status'] == 'ok':
            require('green' in value['answer'] and value['sources'][0]['id'] == 'guide', 'missing evidence')
        else:
            require(value['answer'] is None and not value['sources'], 'fabricated evidence')
    elif op == 'embed':
        require(len(value) == expected['dimensions'], 'wrong embedding dimensions')
        require(abs(math.hypot(*value) - expected['norm']) < 1e-5, 'embedding is not normalized')
        require(abs(value[0] - expected['first']) < .02, 'embedding reference changed')
        cosine = sum(x*y for x, y in zip(value, ref)) / (math.hypot(*value) * math.hypot(*ref))
        metrics['embeddingCosine'] = round(cosine, 8)
        require(cosine > .99, 'embedding cosine below 0.99')
    elif op == 'translate':
        metrics['translation'] = value
        require(value == ref == expected['text'], f'unexpected translation {value!r}')
    elif op == 'vision.classify':
        metrics['classification'] = value[0]['label']
        require(value[0]['label'] == expected['label'], f'wrong top label {value[:1]}')
        require([v['label'] for v in value] == [r['label'] for r in ref], 'ranked labels differ')
        require(all(0 <= v['confidence'] <= 1 and abs(v['confidence']-r['confidence']) < .01
                    for v, r in zip(value, ref)), 'classification confidence mismatch')
    elif op == 'vision.detect':
        require(len(value) == len(ref) and value[0]['labels'][0]['label'] == expected['label'], 'wrong detection')
        metrics['detections'] = [v['labels'][0]['label'] for v in value]
        for v, r in zip(value, ref):
            bounds(v['bounds'])
            score = v['labels'][0]['confidence']
            require(0 <= score <= 1 and abs(score - r['labels'][0]['confidence']) < .01,
                    'object confidence mismatch')
            require(v['labels'][0]['label'] == r['labels'][0]['label'], 'different detection')
            require(max(abs(x-r['bounds'][k]) for k,x in v['bounds'].items()) < .01, 'detection moved')
    elif op == 'ocr':
        require(expected['contains'].lower() in value['text'].lower(), 'known words missing')
        require(len(value['lines']) == len(ref['lines']) >= expected['minLines'], 'wrong line count')
        metrics['ocrSimilarity'] = SequenceMatcher(None, value['text'], ref['text'], autojunk=False).ratio()
        metrics['ocrLines'] = len(value['lines'])
        require(metrics['ocrSimilarity'] >= .95, 'OCR text mismatch')
        for line, other in zip(value['lines'], ref['lines']):
            bounds(line['bounds'])
            require(max(abs(x - other['bounds'][k]) for k, x in line['bounds'].items()) < .02,
                    'OCR line moved')
    elif op == 'transcribe':
        require(expected['contains'] in value['text'].upper(), 'missing transcript phrase')
        if expected.get('synthesized'):
            metrics['speechRoundTrip'] = value['text']
        else:
            ratio = SequenceMatcher(None, value['text'].split(), ref['text'].split()).ratio()
            metrics['transcriptSimilarity'] = ratio
            require(ratio >= .9, 'transcript mismatch')
        require(len(value['segments']) >= expected['minSegments'], 'no word timing')
        last = 0
        for word in value['segments']:
            require(word['text'].strip() and last <= word['start'] < word['end'] <= expected['maxEnd'], 'invalid timing')
            last = word['end']
        require(value['text'] == ' '.join(x['text'] for x in value['segments']), 'transcript segments mismatch')
    elif op == 'speech':
        # MMS samples noise during generation. Compare the produced file, not byte identity.
        metrics['speechSeconds'] = value['duration']
        with wave.open(io.BytesIO(audio), 'rb') as f:
            require(f.getframerate() == value['sampleRate'] == expected['sampleRate'], 'wrong speech rate')
            require(f.getnchannels() == 1 and f.getsampwidth() == 2, 'expected mono PCM16')
            samples = array.array('h', f.readframes(f.getnframes()))
            require(len(samples) == f.getnframes() and max(map(abs, samples)) > 100, 'empty speech')
            require(abs(len(samples) / f.getframerate() - value['duration']) < .001, 'duration mismatch')
            require(expected['minDuration'] < value['duration'] < expected['maxDuration'], 'speech length out of range')
    elif op == 'chat.completion':
        usage = value['usage']
        require(value == ref and 'Paris' in value['text'] and value['finishReason'] == 'length'
                and usage['completion_tokens'] == 7 and usage['total_tokens'] == usage['prompt_tokens'] + 7,
                'different conversation output or token count')
    elif op == 'chat':
        metrics['chat'] = value
        require(expected['contains'].lower() in value.lower() and value == ref, f'different completion {value!r}')
    else:
        require(value == ref, 'JSON results differ')
        if op in ('unload','vector.remove','rag.remove'):
            require(value is True, 'nothing released or removed')


def run_host(name, lines):
    if name == 'python':
        sys.path.insert(0, str(OUT))
        import local_intelligence_sdk as sdk
        values = []
        for line in lines.splitlines():
            if json.loads(line)['op'] == 'chat':
                parts = []
                answer = json.loads(sdk.stream(line, lambda part: parts.append(part) is None))
                require(''.join(parts) == answer, 'lost streaming output')
                try:
                    sdk.stream(line, lambda _: False)
                except ValueError as exc:
                    require('cancelled' in str(exc), exc)
                else:
                    raise ValueError('generation did not cancel')
            else:
                answer = json.loads(sdk.execute(line))
            values.append(answer)
        return values
    commands = {
        'rust': [OUT / 'examples/parity'],
        'typescript': ['node', ROOT / 'sdks/dist/typescript.js'],
        'cpp': [OUT / 'sdk-tests/cpp-smoke'],
        'dart': ['dart', ROOT / 'sdks/flutter/test/parity.dart', OUT / 'native' /
                 ('liblocal_intelligence_sdk.dylib' if sys.platform == 'darwin'
                  else 'liblocal_intelligence_sdk.so')],
        'csharp': ['dotnet', ROOT / 'sdks/tests/dotnet/bin/Debug/net10.0/Smoke.dll'],
    }
    process = subprocess.run(commands[name], check=True, text=True, input=lines,
                             stdout=subprocess.PIPE, timeout=600)
    return [json.loads(line) for line in process.stdout.splitlines()]


def adb(*args, **kwargs):
    return subprocess.check_output([ADB, *args], timeout=300, **kwargs)


def stage(package, speech, defaults=False):
    require(adb('shell', 'getprop', 'ro.kernel.qemu').strip() == b'1', 'Select a test emulator')
    uid_dir = adb('shell', 'run-as', package, 'pwd').decode().strip()
    require(uid_dir.endswith('/' + package), 'Install a debug test app before staging')
    # Only send model fixtures. Never copy other files from the checkout.
    files = {'vocab.txt': ROOT / 'rust/tokenizer/fixtures/vocab.txt'}
    for rel in BERT:
        files['benchmarks/' + rel] = ROOT / 'dist/benchmarks' / rel
    fixtures = {
        'audio': 'jfk.wav asr/model_quantized.onnx asr/vocab.json',
        'chat': 'model_quantized.onnx tokenizer.json',
        'language/minilm': 'model_quantized.onnx vocab.txt',
        'language/opus-en-es': ('config.json source.spm target.spm vocab.json '
                                'encoder_model_quantized.onnx decoder_model_quantized.onnx'),
        'vision': 'coco.txt det.onnx dog.jpg imagenet.txt mobilenet.onnx rec.onnx sample.png yolox.onnx',
    }
    if defaults:
        # The React Native app downloads its own packages from the public CDN.
        fixtures = {'vision': 'dog.jpg sample.png', 'audio': 'jfk.wav',
                    'language/minilm': fixtures['language/minilm']}
        if package != RN:
            for model in DEFAULTS.values():
                manifest = (MODELS / 'audio/kokoro/int8.json' if model == DEFAULTS['speech']
                            else MODELS / 'manifests' / (model + '.json'))
                fixtures['defaults/' + model] = 'metadata.json ' + ' '.join(json.loads(manifest.read_text())['files'])
    elif speech == 'mms-evaluation':
        fixtures['audio/tts'] = 'model_quantized.onnx vocab.json'
    elif speech:
        model = json.loads((MODELS / 'audio/kokoro' / (speech + '.json')).read_text())
        fixtures['audio/' + model['id']] = 'metadata.json ' + ' '.join(model['files'])
    for folder, assets in fixtures.items():
        for asset in assets.split():
            rel = f'{folder}/{asset}'
            path = DATA / rel
            require(path.is_file() and path.resolve() == path, f'Missing or linked fixture {path}')
            files[rel] = path
    adb('shell', 'run-as', package, 'mkdir', '-p', 'files/parity')
    with subprocess.Popen([ADB, 'shell', '-T', 'run-as', package, 'tar', '-C', 'files/parity', '-xf', '-'],
                          stdin=subprocess.PIPE) as proc:
        with tarfile.open(fileobj=proc.stdin, mode='w|', format=tarfile.USTAR_FORMAT) as tar:
            for dest, path in files.items():
                tar.add(path, arcname=dest, recursive=False)
        proc.stdin.close()
        require(proc.wait(timeout=300) == 0, 'model staging failed')
    return Path(uid_dir) / 'files/parity'


def run_device(name, lines, package, ios_app, cdn_model, defaults=False):
    incoming = DATA / f'{name}.jsonl'
    outgoing = DATA / f'{name}.out'
    outgoing.unlink(missing_ok=True)
    incoming.write_text(lines)
    try:
        if name in ('java', 'kotlin'):
            adb('shell', '-T', 'run-as', package, 'sh', '-c',
                f"'cat > files/parity/{name}.jsonl'", input=lines.encode())
            device_out = f'files/parity/{name}.out'
            adb('shell', 'run-as', package, 'rm', '-f', device_out)
            test = f'com.localintelligence.{name.capitalize()}ParityTest'
            result = adb('shell', 'am', 'instrument', '-w', '-e', 'class', test,
                         package + '/androidx.test.runner.AndroidJUnitRunner').decode()
            adb('shell', 'run-as', package, 'rm', '-f', f'files/parity/{name}.jsonl')
            require('OK (1 test)' in result, result)
            outgoing.write_bytes(adb('exec-out', 'run-as', package, 'cat', device_out))
        elif name == 'swift':
            device = os.environ.get('SIMULATOR_UDID')
            require(device, 'Set SIMULATOR_UDID to an installed iOS simulator')
            subprocess.run(['xcodebuild', '-scheme', 'LocalIntelligence', '-destination',
                            'platform=iOS Simulator,id=' + device, '-parallel-testing-enabled', 'NO',
                            '-derivedDataPath', ROOT / 'tmp/sdk-ios', 'test'], cwd=ROOT / 'sdks/ios', check=True)
        else:
            args = ['--ios-app', ios_app] if name == 'react-native-ios' else ['--skip-install']
            if defaults:
                args.append('--cdn-models')
            elif cdn_model:
                args.extend(['--speech-model', cdn_model])
            subprocess.run([sys.executable, ROOT / 'benchmarks/run.py', 'parity', '--requests',
                            incoming, '--responses', outgoing, *args], check=True)
        return [json.loads(line) for line in outgoing.read_text().splitlines()]
    finally:
        incoming.unlink(missing_ok=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--clients', nargs='+', choices=ALL + ['react-native-ios', 'dart'], default=ALL)
    parser.add_argument('--speech', choices=['int8', 'uint8', 'mms-evaluation'], default='int8',
                        help='Use Kokoro or explicitly opt in to non-commercial MMS evaluation')
    parser.add_argument('--cdn-speech', action='store_true',
                        help='Exercise the React Native Kokoro download and cache on the live CDN')
    parser.add_argument('--cdn-models', action='store_true',
                        help='Use installed modelRoot defaults and cold-install the same IDs in React Native')
    parser.add_argument('--report', type=Path, default=DATA / 'results.json')
    parser.add_argument('--ios-app', type=Path, help='Also exercise React Native in the iOS simulator')
    args = parser.parse_args()
    if args.cdn_models and (args.speech != 'int8' or args.cdn_speech):
        parser.error('--cdn-models includes default Kokoro INT8. Omit other speech options.')
    if args.cdn_speech and args.speech == 'mms-evaluation':
        parser.error('MMS evaluation weights are not hosted on the CDN')
    cdn_model = f'kokoro-82m-v1-{args.speech}' if args.cdn_speech else None
    clients = list(dict.fromkeys(['rust', *args.clients]))
    if args.ios_app and 'react-native-ios' not in clients:
        clients.append('react-native-ios')
    if 'react-native-ios' in clients and not args.ios_app:
        parser.error('Supply --ios-app for the iOS React Native client')
    DATA.mkdir(parents=True, exist_ok=True)
    corpus = cases(args.speech)
    reports = {}
    devices = {}
    report = args.report
    report.parent.mkdir(parents=True, exist_ok=True)
    reference = None
    with tempfile.TemporaryDirectory(dir=DATA) as work:
        for name in clients:
            print(f'Running {name} ...', flush=True)
            package = RN if name == 'react-native' else PACKAGE
            reports[name] = dict(passed=False, operations=[], metrics={'speechProfile': args.speech})
            try:
                base = DATA
                if name in ANDROID:
                    if package not in devices:
                        devices[package] = stage(package, None if package == RN and cdn_model else args.speech,
                                                 args.cdn_models)
                    base = devices[package]
                run = Path(work).name + '-' + name
                batch = requests(corpus, base, run, base if name in ANDROID else Path(work), args.cdn_models)
                lines = jsonl(batch)
                values = (run_host(name, lines) if name in HOST or name == 'dart' else
                          run_device(name, lines, package, args.ios_app, cdn_model, args.cdn_models))
                require(len(values) == len(corpus), 'missing or extra SDK responses')
                if name == 'rust':
                    reference = values
                for item, req, value, ref in zip(corpus, batch, values, reference):
                    op = req['op']
                    audio = None
                    if op == 'speech':
                        require(value['outputPath'] == req['outputPath'], 'unexpected speech destination')
                        audio = (adb('exec-out', 'run-as', package, 'cat', req['outputPath'])
                                 if name in ANDROID else Path(req['outputPath']).read_bytes())
                    try:
                        check(op, value, item['expected'], ref, audio, reports[name]['metrics'])
                    except Exception as exc:
                        raise ValueError(f'{op}: {exc}') from exc
                    reports[name]['operations'].append(op)
                if cdn_model and name in ('react-native', 'react-native-ios'):
                    reports[name]['metrics']['cdnModel'] = cdn_model
                if args.cdn_models:
                    reports[name]['metrics']['models'] = DEFAULTS
                    reports[name]['metrics']['installation'] = (
                        'live CDN' if name in ('react-native', 'react-native-ios') else 'modelRoot')
                reports[name]['passed'] = True
                print(f'{name} passed all {len(values)} requests', flush=True)
            except Exception as exc:
                reports[name]['error'] = str(exc)
                print(f'{name} failed: {exc}', file=sys.stderr, flush=True)
                if name == 'rust':
                    break
            finally:
                report.write_text(json.dumps(reports, indent=2) + '\n')
    if len(reports) != len(clients) or any(not entry['passed'] for entry in reports.values()):
        raise SystemExit(f'Parity failed. See {report}')
    print(f'{len(clients)} clients passed. Report: {report}')


if __name__ == '__main__':
    main()
