import { redactPII, reviewDocument } from './sdk/index.mjs';
import sizes from './sizes.mjs';
import { recorder } from './recorder.mjs';

const $ = (id) => document.getElementById(id);
const modes = {
  chat: ['SmolLM2 135M', 'Instruct · INT8', ['chat']],
  documents: ['MiniLM L6', 'Semantic passage search · INT8', ['minilm']],
  pii: ['Pattern matching', 'Built into the browser SDK', []],
  voice: [
    'Voice assistant',
    'Wav2Vec2 · SmolLM2 · Kokoro',
    ['chat', 'transcribe', 'speech', 'headtts'],
  ],
  vision: ['SmolVLM 256M', 'Instruct · Q8', ['SmolVLM']],
  benchmark: ['MiniLM L6', 'Sentence embeddings · INT8', ['minilm']],
};
const mb = (bytes) => (bytes / 1e6).toFixed(1) + ' MB';
const tabs = document.querySelectorAll('[data-mode]');
let mode, worker, state, total, reply;
const received = new Map();
const mic = recorder(
  $('record'),
  (samples) => run({ samples }),
  (error) => setState('Ready', error),
);

function memory() {
  if (mode !== 'pii') return;
  const used = performance.memory?.usedJSHeapSize;
  $('memory').textContent = used ? '≈ ' + mb(used) : 'Unavailable';
}
setInterval(memory, 2000);

function setState(next, message = '') {
  state = next;
  const busy = ['Loading', 'Running', 'Recording'].includes(state);
  $('notice').textContent = message;
  $('state').textContent = next;
  $('state').dataset.active = state === 'Ready' || busy;
  $('load').textContent = busy
    ? 'Cancel'
    : worker
      ? 'Unload model'
      : mode === 'voice'
        ? 'Download models'
        : 'Download model';
  for (const button of document.querySelectorAll('.run'))
    button.disabled =
      state !== 'Ready' && !(button === $('record') && state === 'Recording');
  for (const field of document.querySelectorAll(
    '.desk input, .desk textarea, #sample, #new-chat, .starters button, #replay',
  ))
    field.disabled = state === 'Running';
  memory();
}

function progress(count) {
  const fraction = total ? Math.min(1, count / total) : 0;
  $('progress').value = fraction;
  $('downloaded').textContent = mb(count) + ' / ' + mb(total);
  $('percent').textContent = Math.floor(fraction * 100) + '%';
}

function select(next) {
  mic.close();
  worker?.terminate();
  worker = null;
  mode = next;
  for (const tab of tabs) {
    const active = tab.dataset.mode === mode;
    tab.setAttribute('aria-pressed', active);
    $(tab.dataset.mode).hidden = !active;
  }
  clearChat();
  $('spoken').textContent = $('transcript').textContent = '';
  $('replay').hidden = true;
  $('score').textContent = '—';
  $('timing').textContent = 'Download and setup time excluded';
  $('caption').textContent = $('passages').textContent = '';
  const [name, description, groups] = modes[mode];
  $('model').textContent = name;
  $('description').textContent = description;
  received.clear();
  total = Object.entries(sizes)
    .filter(([file]) => groups.includes(file.split('/')[0]))
    .reduce((sum, [, n]) => sum + n, 0);
  for (const id of ['load', 'progress', 'bytes']) $(id).hidden = !total;
  $('heap-label').textContent = total ? 'WASM heap' : 'Page JS heap';
  $('memory').textContent = '—';
  $('size').textContent = total ? mb(total) : 'No download';
  $('execution').textContent = total ? '—' : 'JavaScript';
  $('speed').textContent = '—';
  progress(0);
  setState(total ? 'Idle' : 'Ready');
  if (mode === 'pii') scan();
  if (
    mode === 'voice' &&
    (!navigator.mediaDevices?.getUserMedia ||
      !window.MediaRecorder ||
      !window.AudioContext)
  ) {
    setState(
      'Unavailable',
      'Use a browser with microphone and audio recording support over HTTPS.',
    );
  }
  $('load').disabled = state === 'Unavailable';
}

function fail(message) {
  if (state === 'Loading') select(mode);
  if (state === 'Running' && mode === 'chat' && !reply.textContent)
    reply.textContent = 'Generation failed.';
  setState(worker ? 'Ready' : 'Error', message);
}

function load() {
  if (worker) return select(mode);
  setState('Loading', 'Loading local runtime…');
  try {
    const active = new Worker(new URL('./inference.mjs', import.meta.url), {
      type: 'module',
    });
    worker = active;
    active.onerror = () => {
      if (worker !== active) return;
      select(mode);
      fail(
        'Cannot start the worker. Use a current browser with WebAssembly support.',
      );
    };
    active.onmessage = ({ data }) => {
      if (worker !== active) return;
      if (data.provider)
        $('memory').textContent = data.heap ? mb(data.heap) : 'Unavailable';
      if (data.provider)
        $('execution').textContent =
          data.provider === 'wasm' ? 'WASM · CPU' : 'WebGPU';
      switch (data.type) {
        case 'error':
          return fail(data.message);
        case 'progress': {
          if (
            data.loaded < sizes[data.file] &&
            data.loaded - (received.get(data.file) || 0) < 250000
          )
            break;
          received.set(data.file, data.loaded);
          const count = Array.from(received.values()).reduce(
            (a, b) => a + b,
            0,
          );
          progress(count);
          $('notice').textContent =
            count >= total ? 'Starting model…' : 'Downloading model files…';
          break;
        }
        case 'ready':
          progress(total);
          setState('Ready', 'Ready for offline use in this tab.');
          $('welcome').querySelector('p').textContent =
            'Send a message or choose a prompt below.';
          break;
        case 'delta':
          reply.textContent += data.delta;
          $('thread').scrollTop = $('thread').scrollHeight;
          break;
        case 'indexing':
          $('notice').textContent =
            'Indexing passage ' + data.id + ' of ' + data.total;
          break;
        case 'trial':
          $('timing').textContent = data.count + ' of 20 runs';
          break;
        case 'result':
          finish(data);
      }
    };
    active.postMessage({
      type: 'load',
      mode,
      provider: mode === 'benchmark' ? $('provider').value : 'wasm',
    });
  } catch {
    fail('Module workers are unavailable in this browser.');
  }
}
$('load').onclick = load;
for (const tab of tabs)
  tab.onclick = () => {
    if (mode !== tab.dataset.mode) select(tab.dataset.mode);
  };
$('provider').onchange = () => select('benchmark');

function run(input = {}) {
  if (!worker || !['Ready', 'Recording'].includes(state)) return;
  setState('Running', 'Running locally…');
  $('speed').textContent = '—';
  worker.postMessage({ type: 'run', mode, ...input });
}

function finish(data) {
  $('speed').textContent = data.speed;
  setState('Ready');
  if (mode === 'benchmark') {
    $('score').textContent = data.speed;
    $('timing').textContent =
      'Median ' +
      data.median.toFixed(1) +
      ' ms · p95 ' +
      data.p95.toFixed(1) +
      ' ms · Total ' +
      data.total.toFixed(1) +
      ' ms';
  } else if (mode === 'documents') {
    $('passages').textContent = data.sources.length
      ? data.sources.map((s) => 'Passage ' + s.id + ' · ' + s.text).join('\n\n')
      : 'No close passage found. Try a more specific question.';
  } else {
    reply.textContent =
      data.answer || 'No answer generated. Try a different question.';
    if (mode === 'voice') {
      $('transcript').textContent = 'You · ' + data.transcript;
      $('replay').hidden = false;
      mic.play(data.audio);
    }
    if (mode === 'chat') $('chat-input').focus();
  }
}

function clearChat() {
  worker?.postMessage({ type: 'clear' });
  $('thread').replaceChildren($('welcome'));
  $('welcome').hidden = false;
  $('welcome').querySelector('p').textContent = worker
    ? 'Send a message or choose a prompt below.'
    : 'Download the model to start chatting, or pick a prompt to try.';
  $('chat-input').value = '';
}
$('new-chat').onclick = clearChat;
for (const button of document.querySelectorAll('.starters button'))
  button.onclick = () => {
    $('chat-input').value = button.textContent;
    $('chat-input').focus();
  };
$('chat-input').form.onsubmit = (event) => {
  event.preventDefault();
  const prompt = $('chat-input').value.trim();
  if (!prompt || state !== 'Ready') return;
  $('welcome').hidden = true;
  const user = document.createElement('p');
  user.className = 'user';
  user.textContent = prompt;
  reply = document.createElement('p');
  reply.className = 'assistant';
  $('thread').append(user, reply);
  $('thread').scrollTop = $('thread').scrollHeight;
  $('chat-input').value = '';
  run({ prompt });
};

function highlight(element, text, findings) {
  const fragment = document.createDocumentFragment();
  let end = 0;
  for (const hit of findings) {
    const mark = document.createElement('mark');
    mark.textContent = text.slice(hit.start, hit.end);
    mark.title = hit.type;
    fragment.append(text.slice(end, hit.start), mark);
    end = hit.end;
  }
  fragment.append(text.slice(end));
  element.replaceChildren(fragment);
}
function scan() {
  const input = $('raw').value;
  const start = performance.now();
  try {
    const { text, findings } = redactPII(input);
    $('speed').textContent =
      (performance.now() - start).toFixed(2) + ' ms/scan';
    $('hits').textContent =
      findings.length +
      ' possible identifier' +
      (findings.length === 1 ? '' : 's');
    highlight($('marked'), input, findings);
    $('masked').textContent = text;
  } catch (error) {
    $('hits').textContent = error.message;
    $('masked').textContent = $('marked').textContent = '';
  }
}
$('raw').oninput = scan;
$('clear-pii').onclick = () => {
  $('raw').value = '';
  scan();
  $('raw').focus();
};

let revision = 0;
function review({ source, text, findings }) {
  $('review-count').textContent =
    'Original text · ' +
    findings.length +
    ' suggested redaction' +
    (findings.length === 1 ? '' : 's');
  highlight($('source'), source, findings);
  $('draft').value = text;
  $('passages').textContent = '';
}
$('sample').onclick = () => {
  revision++;
  const source =
    'Contact sam@example.org about group bookings.\n\nThe museum opens at 10 am on Saturdays. Children enter free.\n\nFor accessibility requests, call (415) 555-0182.';
  $('document-file').value = '';
  review({ source, ...redactPII(source) });
  $('doc-input').value = 'When does the museum open on Saturdays?';
};
$('document-file').onchange = async () => {
  const file = $('document-file').files[0];
  if (!file) return;
  const current = ++revision;
  review({ source: '', text: '', findings: [] });
  $('doc-input').value = '';
  try {
    const result = await reviewDocument(file);
    if (current === revision) review(result);
  } catch {
    if (current === revision)
      $('passages').textContent =
        'Choose a non-empty UTF-8 text file up to 64 KiB.';
  }
};
$('draft').oninput = () => {
  revision++;
  $('passages').textContent = '';
};
$('doc-input').form.onsubmit = (event) => {
  event.preventDefault();
  const prompt = $('doc-input').value.trim();
  const reviewed = $('draft').value;
  if (!reviewed.trim() || !prompt)
    return fail('Review the text and enter a question.');
  $('passages').textContent = '';
  run({ prompt, reviewed });
};

$('photo').onchange = () => {
  const image = $('photo').files[0];
  const preview = $('preview');
  if (preview.src) URL.revokeObjectURL(preview.src);
  preview.hidden = true;
  $('caption').textContent = '';
  if (!image) return;
  if (
    image.size > 16 * 1024 * 1024 ||
    !/^image\/(jpeg|png|webp)$/.test(image.type)
  )
    return fail('Choose a JPEG, PNG or WebP up to 16 MiB.');
  preview.src = URL.createObjectURL(image);
  preview.hidden = false;
};
$('image-input').form.onsubmit = (event) => {
  event.preventDefault();
  if ($('preview').hidden) return fail('Choose an image first.');
  reply = $('caption');
  reply.textContent = '';
  run({ image: $('photo').files[0], prompt: $('image-input').value.trim() });
};
$('bench').onclick = () => {
  $('score').textContent = '—';
  $('timing').textContent = 'Warming up…';
  run();
};
$('record').onclick = () => {
  if (state === 'Recording') return mic.stop();
  reply = $('spoken');
  reply.textContent = $('transcript').textContent = '';
  $('replay').hidden = true;
  setState('Recording', 'Press stop to send your question.');
  mic.start();
};
$('replay').onclick = () => mic.play();
window.addEventListener('pagehide', () => select(mode));
$('sample').click();
select('chat');
