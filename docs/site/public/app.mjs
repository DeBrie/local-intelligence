import { guide, search, strictExamples } from './search.mjs';

const $ = (id) => document.getElementById(id);
const question = $('question');
const suggestions = document.querySelectorAll('[data-query]');
const editor = $('editor');
const fields = [$('p1'), $('p2'), $('p3')];
let pages = [...guide];
let current = 1;
let match;

function showPage(number) {
  current = number;
  $('number').textContent = String(current).padStart(2, '0');
  $('page-count').textContent = 'Page ' + current + ' of ' + pages.length;
  const sample = pages.every((text, i) => text === guide[i]);
  $('title').textContent = sample ? 'Northline Rail' : 'Local document';
  $('doc-type').textContent = sample ? 'Passenger guide' : 'Preview';
  $('page-title').textContent = sample
    ? ['Luggage', 'Bicycles', 'Refunds'][current - 1]
    : 'Page ' + current;
  $('page-text').textContent = pages[current - 1].trim() || 'Blank page';
  $('page-text').classList.toggle('highlight', current === match?.page);
  $('prev').disabled = current === 1;
  $('next').disabled = current === pages.length;
}

function runSearch() {
  const query = question.value.trim();
  match = search(pages, query);
  for (const button of suggestions) {
    button.setAttribute('aria-pressed', button.dataset.query === query);
  }
  $('status').textContent = !query
    ? 'Ready'
    : match
      ? 'Top passage'
      : 'No match';
  $('quote').textContent = !query
    ? 'Type a question or choose an example.'
    : match
      ? '“' + match.text + '”'
      : 'No shared keywords. Try words that appear in the document.';
  $('citation').hidden = !match;
  $('citation').textContent = match ? 'View page ' + match.page + ' ↗' : '';
  showPage(match?.page ?? current);
}

$('search').addEventListener('submit', (event) => {
  event.preventDefault();
  runSearch();
});
question.addEventListener('input', runSearch);
for (const button of suggestions) {
  button.addEventListener('click', () => {
    question.value = button.dataset.query;
    runSearch();
  });
}
$('prev').addEventListener('click', () => showPage(current - 1));
$('next').addEventListener('click', () => showPage(current + 1));
$('citation').addEventListener('click', () => showPage(match.page));
runSearch();

function fillEditor(texts) {
  fields.forEach((field, i) => {
    field.value = texts[i];
    field.setCustomValidity('');
  });
}
$('edit').addEventListener('click', () => {
  fillEditor(pages);
  editor.showModal();
});
$('close').addEventListener('click', () => editor.close());
$('restore').addEventListener('click', () => fillEditor(guide));
$('pages').addEventListener('input', () => fields[0].setCustomValidity(''));
$('pages').addEventListener('submit', (event) => {
  event.preventDefault();
  const updated = fields.map((field) => field.value);
  if (!updated.some((text) => text.trim())) {
    fields[0].setCustomValidity('Enter text on at least one page.');
    fields[0].reportValidity();
    return;
  }
  pages = updated;
  editor.close();
  runSearch();
  question.focus();
});

const quickstarts = {
  node: {
    install: 'npm install https://github.com/DeBrie/local-intelligence/releases/download/0.2.1/local-intelligence-sdk-0.2.1.tgz',
    requirements:
      'Use Node.js 22+ on macOS or Linux. In a new project, save this example as guide.cjs and run node guide.cjs.',
    file: 'guide.cjs',
    example: `const { execute } = require('@local-intelligence/sdk');
const databasePath = './guide.sqlite';

execute({
  op: 'rag.index', databasePath, id: 'rail',
  text: 'Bicycles travel free on weekend trains.',
  metadata: { page: 2 },
});

const result = execute({
  op: 'rag.answer', databasePath,
  question: 'When do bicycles travel free?',
  answerMode: 'strict',
});

console.log(result.answer, result.sources);`,
  },
  python: {
    install: "python3 -m pip install 'local-intelligence-sdk[onnx]==0.2.1'",
    requirements:
      'Use a virtual environment on Apple Silicon macOS or Linux x64. Save this example as guide.py and run python3 guide.py.',
    file: 'guide.py',
    example: `import json
from local_intelligence_sdk import execute

def call(**request):
    request["databasePath"] = "./guide.sqlite"
    return json.loads(execute(json.dumps(request)))

call(op="rag.index", id="rail", metadata={"page": 2},
     text="Bicycles travel free on weekend trains.")

result = call(op="rag.answer", answerMode="strict",
              question="When do bicycles travel free?")

print(result["answer"], result["sources"])`,
  },
  mobile: {
    install: 'npm install https://github.com/DeBrie/local-intelligence/releases/download/v0.4.0/local-intelligence-core-0.4.0.tgz',
    requirements:
      'Use React Native 0.76+ with the New Architecture. For iOS, run pod install in ios. Rebuild your app, then call searchGuide with an absolute SQLite path in app storage.',
    file: 'guide.ts',
    example: `import { executeLocal } from '@local-intelligence/core';

export async function searchGuide(databasePath: string) {
  await executeLocal({
    op: 'rag.index', databasePath, id: 'rail',
    text: 'Bicycles travel free on weekend trains.',
    metadata: { page: 2 },
  });
  return executeLocal({
    op: 'rag.answer', databasePath,
    question: 'When do bicycles travel free?',
    answerMode: 'strict',
  });
}`,
  },
};

const platforms = document.querySelectorAll('[data-lang]');
const copyButtons = document.querySelectorAll('[data-copy]');
function selectPlatform(lang) {
  for (const button of platforms) {
    button.setAttribute('aria-pressed', button.dataset.lang === lang);
  }
  for (const [id, text] of Object.entries(quickstarts[lang]))
    $(id).textContent = text;
  for (const button of copyButtons)
    button.textContent =
      button.dataset.copy === 'install' ? 'Copy command' : 'Copy code';
}
for (const button of platforms) {
  button.addEventListener('click', () => {
    const lang = button.dataset.lang;
    selectPlatform(lang);
    const url = new URL(location.href);
    url.searchParams.set('lang', lang);
    url.hash = 'quickstart';
    history.replaceState(null, '', url);
  });
}
for (const button of copyButtons) {
  const target = $(button.dataset.copy);
  const original = button.textContent;
  let timer;
  button.addEventListener('click', async () => {
    clearTimeout(timer);
    try {
      await navigator.clipboard.writeText(target.textContent);
      button.textContent = 'Copied';
    } catch {
      const range = document.createRange();
      range.selectNodeContents(target);
      window.getSelection().removeAllRanges();
      window.getSelection().addRange(range);
      button.textContent = 'Selected · copy manually';
    }
    $('copied').textContent = button.textContent;
    timer = setTimeout(() => {
      button.textContent = original;
      $('copied').textContent = '';
    }, 2500);
  });
}
const requested = new URLSearchParams(location.search).get('lang');
selectPlatform(Object.hasOwn(quickstarts, requested) ? requested : 'python');

const scenario = $('scenario');
const request = JSON.parse($('request').textContent);
for (const example of strictExamples)
  scenario.add(new Option(example.question));
function showExample() {
  const example = strictExamples[scenario.selectedIndex];
  $('request').textContent = JSON.stringify(
    { ...request, question: example.question },
    null,
    2,
  );
  $('outcome').textContent = example.answer
    ? example.answer + ' — Page ' + example.page
    : example.status + ' · ' + example.reason;
}
scenario.addEventListener('change', showExample);
showExample();
