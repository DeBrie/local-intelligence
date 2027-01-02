import { useCallback, useEffect, useRef, useState } from 'react';
import type { LocalAIClient, ReviewOptions } from './localAI';

type Review = ReturnType<LocalAIClient['documents']['fromPages']>;
type Answer = Awaited<ReturnType<Review['ask']>>;
type State = {
  status:
    | 'idle'
    | 'extracting'
    | 'review'
    | 'indexing'
    | 'ready'
    | 'asking'
    | 'error';
  review?: Review;
  result?: Answer;
  error?: Error;
};

/** Review pages before indexing. Reset clears UI state, without deleting saved data. */
export function useDocument(ai: LocalAIClient) {
  const [state, setState] = useState<State>({ status: 'idle' });
  const active = useRef<symbol | null>(null);
  const mounted = useRef(false);
  const reset = useCallback(() => {
    active.current = null;
    setState({ status: 'idle' });
  }, []);
  useEffect(() => {
    mounted.current = true;
    reset();
    return () => {
      mounted.current = false;
      active.current = null;
    };
  }, [ai, reset]);

  const run = useCallback(async (start: State, task: () => Promise<State>) => {
    if (!mounted.current || active.current) return;
    const token = Symbol();
    active.current = token;
    setState(start);
    try {
      const next = await task();
      if (active.current === token) setState(next);
    } catch (error) {
      if (active.current === token)
        setState({
          ...start,
          status: 'error',
          error: error instanceof Error ? error : new Error(String(error)),
        });
    } finally {
      if (active.current === token) active.current = null;
    }
  }, []);
  const { review } = state;
  return {
    ...state,
    reset,
    open: (filePath: string, id: string, options?: ReviewOptions) =>
      run({ status: 'extracting' }, async () => {
        const doc = await ai.documents.open(filePath, id);
        return { status: 'review', review: await doc.redact(options) };
      }),
    fromPages: (id: string, pages: readonly string[]) =>
      run({ status: 'extracting' }, async () => ({
        status: 'review',
        review: ai.documents.fromPages(id, pages),
      })),
    index: (approved?: readonly string[]) =>
      run({ status: 'indexing', review }, async () => {
        if (!review) throw new Error('Open a document before indexing');
        await review.index(approved);
        return { status: 'ready', review };
      }),
    ask: (question: string) =>
      run({ status: 'asking', review }, async () => {
        if (!review) throw new Error('Open and index a document before asking');
        return { status: 'ready', review, result: await review.ask(question) };
      }),
  };
}
