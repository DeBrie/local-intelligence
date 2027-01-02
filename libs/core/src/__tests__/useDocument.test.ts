import { createElement } from 'react';
import { createClient, type Run } from '../localAI';
import { useDocument } from '../useDocument';

const { act, create } = jest.requireActual('react-test-renderer');
const run = jest.fn();
const ai = createClient(run as Run, jest.fn(), {
  modelRoot: '/models',
  databasePath: '/safe.sqlite',
});
let doc: ReturnType<typeof useDocument>;
let unmount: () => void;
function Fixture() {
  doc = useDocument(ai);
  return null;
}
beforeEach(() => {
  run.mockReset();
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
  act(() => {
    unmount = create(createElement(Fixture)).unmount;
  });
});
afterEach(() => {
  act(() => unmount());
  Reflect.deleteProperty(globalThis, 'IS_REACT_ACT_ENVIRONMENT');
});

it('extracts with masking, saves only approved pages and asks within the document', async () => {
  run.mockResolvedValueOnce({ pages: ['check me', 'cost'], redactions: 1 });
  await act(() => doc.open('/sample.pdf', 'opaque'));
  expect(doc.status).toBe('review');
  expect(run.mock.calls[0][0]).toMatchObject({
    op: 'document.extract',
    redactPII: true,
  });
  await act(() => doc.ask('Cost?'));
  expect(doc.error?.message).toContain('index');
  await act(() => doc.index(['wrong length']));
  expect(run).toHaveBeenCalledTimes(1);
  await act(() => doc.index(['', 'cost']));
  expect(run.mock.calls[1][0]).toEqual({
    op: 'document.ingest',
    id: 'opaque',
    databasePath: '/safe.sqlite',
    reviewedPages: ['', 'cost'],
  });
  run.mockResolvedValueOnce({ status: 'no_match', answer: null, sources: [] });
  await act(() => doc.ask('Unknown?'));
  expect(run.mock.calls[2][0]).toMatchObject({
    documentIds: ['opaque'],
    answerMode: 'strict',
  });
  expect(doc.result?.citations).toEqual([]);
});

it('drops stale extraction results after reset and suppresses duplicate requests', async () => {
  let finish!: (value: unknown) => void;
  run.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        finish = resolve;
      }),
  );
  let pending!: Promise<void>;
  await act(async () => {
    pending = doc.open('/one.txt', 'one');
    void doc.open('/two.txt', 'two');
  });
  expect(run).toHaveBeenCalledTimes(1);
  act(() => doc.reset());
  await act(() => doc.fromPages('three', ['new']));
  await act(async () => {
    finish({ pages: ['old'], redactions: 0 });
    await pending;
  });
  expect(doc.review?.pages).toEqual(['new']);
});
