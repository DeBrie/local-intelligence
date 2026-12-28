import React from 'react';
import { fireEvent, render, waitFor } from '@testing-library/react-native';
import { generate } from '@local-intelligence/chat';
import { translate } from '@local-intelligence/translation';
import { extractText } from '@local-intelligence/ocr';
import { demos } from './index';
import { Samples } from './ui';
import { ChatDemo, TranslationDemo } from './Language';
import { Rag } from '@local-intelligence/rag';
import { OcrDemo, TicketDemo } from './Media';
import { VectorDemo } from './Retrieval';

jest.mock('@react-navigation/elements', () => ({ useHeaderHeight: () => 56 }));
jest.mock('react-native-safe-area-context', () => ({
  useSafeAreaInsets: () => ({ bottom: 0 }),
}));
jest.mock('react-native-svg', () => ({
  __esModule: true,
  default: 'Svg',
  Path: 'Path',
}));
jest.mock('@local-intelligence/chat', () => ({ generate: jest.fn() }));
jest.mock('@local-intelligence/core', () => ({ initialize: jest.fn() }));
jest.mock('@local-intelligence/translation', () => ({ translate: jest.fn() }));
jest.mock('@local-intelligence/ocr', () => ({ extractText: jest.fn() }));
jest.mock('@local-intelligence/vision', () => ({}));
jest.mock('react-native-image-picker', () => ({}));
jest.mock('@local-intelligence/speech', () => ({}));
jest.mock('@local-intelligence/transcription', () => ({}));
jest.mock('@local-intelligence/vector-store', () => ({}));
jest.mock('@local-intelligence/rag', () => ({ Rag: jest.fn() }));

it.each(demos)(
  'opens $title without starting inference',
  ({ component: Screen }) => {
    const view = render(
      <Samples.Provider value="/demo">
        <Screen />
      </Samples.Provider>,
    );
    expect(view.getAllByRole('button').length).toBeGreaterThan(0);
  },
);

it('streams a partial reply and cancels generation when leaving', async () => {
  let signal: AbortSignal | undefined;
  jest.mocked(generate).mockImplementationOnce(async (_, options) => {
    signal = options?.signal;
    options?.onDelta?.('Partial reply');
    return new Promise((resolve) =>
      signal?.addEventListener('abort', () => resolve('late')),
    );
  });
  const view = render(<ChatDemo />);
  fireEvent.press(view.getByText('Generate reply'));
  expect(await view.findByText('Partial reply')).toBeTruthy();
  view.unmount();
  expect(signal?.aborted).toBe(true);
});

it('clears stale translations when editing and supports retry', async () => {
  jest
    .mocked(translate)
    .mockRejectedValueOnce(new Error('Offline'))
    .mockResolvedValueOnce('Hola');
  const view = render(<TranslationDemo />);
  fireEvent.changeText(view.getByLabelText('English'), 'Hello');
  fireEvent.press(view.getByText('Translate to Spanish'));
  expect(await view.findByText('Offline')).toBeTruthy();
  fireEvent.press(view.getByText('Translate to Spanish'));
  expect(await view.findByText('Hola')).toBeTruthy();
  fireEvent.press(view.getByText('Dining'));
  expect(view.queryByText('Hola')).toBeNull();
});

it('passes the bundled ticket path to OCR', async () => {
  jest
    .mocked(extractText)
    .mockResolvedValueOnce({ text: 'Platform 6', lines: [] });
  const view = render(
    <Samples.Provider value="/demo">
      <OcrDemo />
    </Samples.Provider>,
  );
  fireEvent.press(view.getByText('Read ticket'));
  await waitFor(() =>
    expect(extractText).toHaveBeenCalledWith('/demo/ticket.png'),
  );
  expect(await view.findByText('Platform 6')).toBeTruthy();
});

it('rejects a zero query before opening SQLite', async () => {
  const view = render(<VectorDemo />);
  fireEvent.changeText(
    view.getByLabelText('Weights for nature, art and food'),
    '0, 0, 0',
  );
  fireEvent.press(view.getByText('Search vectors'));
  expect(await view.findByText(/at least one above zero/)).toBeTruthy();
});

it('indexes only recognized ticket text and closes the temporary index', async () => {
  jest
    .mocked(extractText)
    .mockResolvedValueOnce({ text: 'Platform 6', lines: [] });
  const ticket = {
    initialize: jest.fn(),
    index: jest.fn(),
    close: jest.fn(),
    answer: jest.fn().mockResolvedValue({
      answer: '[1] Platform 6',
      sources: [{ id: 'ticket.png' }],
    }),
  };
  jest.mocked(Rag).mockImplementationOnce(() => ticket as unknown as Rag);
  const view = render(
    <Samples.Provider value="/demo">
      <TicketDemo />
    </Samples.Provider>,
  );
  fireEvent.press(view.getByText('Read ticket'));
  fireEvent.press(await view.findByText('Find a passage'));
  expect(await view.findByText('[1] Platform 6')).toBeTruthy();
  expect(Rag).toHaveBeenCalledWith({ databasePath: ':memory:' });
  expect(ticket.index).toHaveBeenCalledWith({
    id: 'ticket.png',
    text: 'Platform 6',
  });
  expect(ticket.close).toHaveBeenCalledTimes(1);
});
