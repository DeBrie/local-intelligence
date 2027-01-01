import { models, runs } from './downloads/data.mjs';

const byId = (id) => document.getElementById(id);
function element(tag, text) {
  const node = document.createElement(tag);
  node.textContent = text;
  return node;
}

const tasks = {
  chat: 'Chat',
  ocr: 'Read text',
  pii: 'Mask personal data',
  sentiment: 'Sentiment',
  speech: 'Speech synthesis',
  transcribe: 'Transcription',
  translate: 'Translation',
  embed: 'Text embeddings',
  'semantic-search': 'Semantic search',
  'vision.classify': 'Classify images',
  'vision.detect': 'Detect objects',
  'vision.embed': 'Image search',
};
for (const op of [...new Set(models.map((model) => model.operation))].sort())
  byId('task').add(new Option(tasks[op] || op, op));

const largest = Math.max(...models.map((model) => model.bytes));
function meter(value, max) {
  const bar = document.createElement('progress');
  bar.max = max;
  bar.value = value;
  bar.setAttribute('aria-hidden', 'true');
  return bar;
}

function card(model) {
  const article = document.createElement('article');
  const tag = element(
    'div',
    (tasks[model.operation] || model.operation) +
      (model.default ? ' · Default' : ''),
  );
  tag.className = 'kicker';
  const details = document.createElement('details');
  const android = model.format === 'TFLITE';
  details.append(
    element('summary', android ? 'Android setup' : 'Setup command'),
  );
  if (android) {
    details.append(
      element(
        'p',
        'Use Model Management in the Android Playground for this TFLite model.',
      ),
    );
  } else {
    details.append(
      element(
        'code',
        'local-intelligence setup ' + model.id + ' --root ./models',
      ),
    );
    if (model.format === 'GGUF')
      details.append(element('p', 'Inference requires a GGUF-enabled build.'));
  }
  article.append(
    tag,
    element('h3', model.name),
    element('code', model.id),
    element('strong', (model.bytes / 1e6).toFixed(1) + ' MB · ' + model.format),
    meter(Math.log1p(model.bytes / 1e6), Math.log1p(largest / 1e6)),
    details,
  );
  return article;
}

function render() {
  const query = byId('filter').value.trim().toLowerCase();
  const task = byId('task').value;
  const budget = Number(byId('budget').value);
  const matches = models.filter(
    (m) =>
      (!task || task === m.operation) &&
      (!budget || m.bytes <= budget * 1e6) &&
      (m.name + ' ' + m.id).toLowerCase().includes(query),
  );
  byId('count').textContent = matches.length
    ? matches.length + ' of ' + models.length + ' models'
    : 'No matches. Try a larger budget or another task.';
  byId('catalogue').replaceChildren(
    ...matches.sort((a, b) => a.bytes - b.bytes).map(card),
  );
}
for (const field of ['task', 'filter', 'budget'])
  byId(field).addEventListener('input', render);
render();

const notes = {
  medianMs:
    'Lower is faster. Median time for a complete warm request, including tokenization and prefill.',
  firstMs:
    'Lower is faster. The first request includes loading after hashing the graph.',
  tokensPerSecond:
    'Higher is faster. Total completion tokens divided by total warm request time.',
  matches:
    'A keyword can appear in a wrong answer. Both larger models mentioned 11 while incorrectly claiming 3 was larger.',
};
function chart() {
  const key = byId('metric').value;
  const max =
    key === 'matches'
      ? runs[0].count
      : Math.max(...runs.map((run) => run[key]));
  byId('bars').replaceChildren(
    ...runs.map((run) => {
      const row = document.createElement('div');
      const unit =
        key === 'matches'
          ? ' / ' + run.count
          : key === 'tokensPerSecond'
            ? ' tok/s'
            : ' ms';
      row.append(
        element('span', run.name),
        meter(run[key], max),
        element('strong', run[key] + unit),
      );
      return row;
    }),
  );
  byId('interpretation').textContent = notes[key];
}
byId('metric').addEventListener('change', chart);
chart();
