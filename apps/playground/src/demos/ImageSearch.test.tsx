import React from 'react';
import { fireEvent, render, waitFor } from '@testing-library/react-native';
import { launchImageLibrary } from 'react-native-image-picker';
import { models } from '@local-intelligence/core';
import { embedImage, embedImageQuery } from '@local-intelligence/vision';
import { VectorStore } from '@local-intelligence/vector-store';
import { ImageSearchDemo } from './ImageSearch';
import { ModelRoot, Samples } from './ui';

jest.mock('@react-navigation/elements', () => ({ useHeaderHeight: () => 56 }));
jest.mock('react-native-safe-area-context', () => ({
  useSafeAreaInsets: () => ({ bottom: 0 }),
}));
jest.mock('react-native-svg', () => ({
  __esModule: true,
  default: 'Svg',
  Path: 'Path',
}));
jest.mock('react-native-image-picker', () => ({
  launchImageLibrary: jest.fn(),
}));
jest.mock('@local-intelligence/core', () => ({
  models: jest.fn(async () => ({ state: 'missing' })),
}));
jest.mock('@local-intelligence/vision', () => ({
  embedImage: jest.fn(async () => [1, 0]),
  embedImageQuery: jest.fn(async () => [0, 1]),
}));
jest.mock('@local-intelligence/vector-store', () => ({
  VectorStore: jest.fn(),
}));

const store = {
  initialize: jest.fn(),
  upsert: jest.fn(),
  close: jest.fn(),
  search: jest.fn(),
};
function open() {
  return render(
    <ModelRoot.Provider value="/models">
      <Samples.Provider value="/demo">
        <ImageSearchDemo />
      </Samples.Provider>
    </ModelRoot.Provider>,
  );
}

beforeEach(() => {
  jest.clearAllMocks();
  jest
    .mocked(VectorStore)
    .mockImplementation(() => store as unknown as VectorStore);
  store.search.mockResolvedValue([
    { id: '/demo/retriever.jpg', similarity: 1 },
    { id: '/demo/chelsea.png', similarity: 0.69781 },
  ]);
});

it('indexes once, ranks by text and reuses the selected vector without showing a self-match', async () => {
  const view = open();
  expect(embedImage).not.toHaveBeenCalled();
  expect(models).not.toHaveBeenCalledWith(
    'download',
    'vision.embed',
    '/models',
  );
  fireEvent.changeText(view.getByLabelText('Describe a photo'), '  my pet ');
  fireEvent.press(view.getByText('Search photos'));
  expect(await view.findByText('1.000')).toBeTruthy();
  expect(embedImageQuery).toHaveBeenCalledWith('my pet', {
    modelRoot: '/models',
  });
  expect(embedImage).toHaveBeenCalledTimes(6);
  expect(store.search).toHaveBeenCalledWith([0, 1], {
    limit: 6,
    minSimilarity: -1,
  });
  fireEvent.press(view.getByLabelText('Search with Golden retriever'));
  expect(view.queryByText('1.000')).toBeNull();
  fireEvent.press(view.getByText('Search photos'));
  expect(await view.findByText('0.698')).toBeTruthy();
  expect(view.queryByLabelText('Search with Golden retriever')).toBeNull();
  expect(store.search).toHaveBeenLastCalledWith([1, 0], {
    limit: 6,
    minSimilarity: -1,
  });
  expect(embedImage).toHaveBeenCalledTimes(6);
  expect(store.close).toHaveBeenCalledTimes(2);
  fireEvent.press(view.getByText('Text'));
  expect(view.queryByText('0.698')).toBeNull();
  view.unmount();
  expect(models).toHaveBeenCalledWith('unload', 'vision.embed', '/models');
});

it('uses only picked photos, including a separate query, and restores samples', async () => {
  jest
    .mocked(launchImageLibrary)
    .mockResolvedValueOnce({
      assets: [
        { uri: 'file:///local/a%20b.jpg' },
        { uri: 'file:///local/c.png' },
      ],
    })
    .mockResolvedValueOnce({ assets: [{ uri: 'file:///local/query.jpg' }] });
  store.search.mockResolvedValueOnce([{ id: '/local/c.png', similarity: 0.8 }]);
  const view = open();
  fireEvent.press(view.getByText('Use my photos'));
  expect(await view.findByText(/My photos/)).toBeTruthy();
  fireEvent.press(view.getByText('Photo'));
  fireEvent.press(view.getByText('Choose a query photo'));
  await view.findByLabelText('Query photo');
  fireEvent.press(view.getByText('Search photos'));
  expect(await view.findByText('0.800')).toBeTruthy();
  expect(jest.mocked(embedImage).mock.calls.map(([path]) => path)).toEqual([
    '/local/a b.jpg',
    '/local/c.png',
    '/local/query.jpg',
  ]);
  expect(store.upsert).toHaveBeenCalledWith([
    { id: '/local/a b.jpg', embedding: [1, 0] },
    { id: '/local/c.png', embedding: [1, 0] },
  ]);
  fireEvent.press(view.getByText('Use sample photos'));
  expect(view.getByLabelText('Search with Golden retriever')).toBeTruthy();
});

it('allows retry after a download failure and stops indexing after unmount', async () => {
  jest
    .mocked(models)
    .mockResolvedValueOnce({ state: 'missing' } as Awaited<
      ReturnType<typeof models>
    >)
    .mockRejectedValueOnce(new Error('Offline'));
  const view = open();
  fireEvent.press(view.getByText('Search photos'));
  expect(await view.findByText('Offline')).toBeTruthy();
  expect(embedImage).not.toHaveBeenCalled();
  let finish!: (vector: number[]) => void;
  jest.mocked(embedImage).mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        finish = resolve;
      }),
  );
  fireEvent.press(view.getByText('Search photos'));
  await waitFor(() => expect(embedImage).toHaveBeenCalledTimes(1));
  view.unmount();
  finish([1, 0]);
  await waitFor(() => expect(store.close).toHaveBeenCalledTimes(2));
  expect(embedImage).toHaveBeenCalledTimes(1);
  expect(store.search).not.toHaveBeenCalled();
});
