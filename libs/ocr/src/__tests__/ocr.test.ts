import { extractText } from '../index';
import { prepareDefaultModel, executeLocal } from '@local-intelligence/core';
const mockNative = { extractText: jest.fn() };
jest.mock('@local-intelligence/core', () => ({
  initialize: jest.fn(),
  prepareDefaultModel: jest.fn().mockResolvedValue('/cache/ocr.model'),
  executeLocal: jest.fn(),
}));
jest.mock('react-native', () => ({
  TurboModuleRegistry: { getEnforcing: () => mockNative },
}));

beforeEach(() => jest.clearAllMocks());

it('passes local files and preserves line geometry with either provider', async () => {
  const result = {
    text: 'one',
    lines: [{ text: 'one', bounds: { x: 0, y: 0, width: 0.2, height: 0.3 } }],
  };
  jest.mocked(executeLocal).mockResolvedValueOnce(result);
  await expect(extractText('https://example.org')).rejects.toThrow(
    'local image',
  );
  await expect(extractText('/page.png')).resolves.toEqual(result);
  expect(prepareDefaultModel).toHaveBeenCalledTimes(1);
  expect(prepareDefaultModel).toHaveBeenCalledWith('ocr');
  expect(executeLocal).toHaveBeenCalledWith({
    op: 'ocr',
    imagePath: '/page.png',
    modelPath: '/cache/ocr.model',
  });
  mockNative.extractText.mockResolvedValue(result);
  await expect(
    extractText('/page.png', { provider: 'platform' }),
  ).resolves.toEqual(result);
  expect(mockNative.extractText).toHaveBeenCalledTimes(1);
  expect(mockNative.extractText).toHaveBeenCalledWith('/page.png');
});

it('does not silently switch providers after a download failure', async () => {
  jest.mocked(prepareDefaultModel).mockRejectedValueOnce(new Error('offline'));
  await expect(extractText('/page.png')).rejects.toThrow('offline');
  expect(mockNative.extractText).not.toHaveBeenCalled();
  expect(executeLocal).not.toHaveBeenCalled();
});

it('requests optional tables from the SDK and keeps original line indices', async () => {
  const tables = [
    {
      rows: [
        [0, 1],
        [2, 3],
        [4, 5],
      ],
    },
  ];
  const bounds = { x: 0, y: 0, width: 0.1, height: 0.1 };
  const lines = ['Item', 'Count', 'Milk', '2', 'Bread', '3'].map((text) => ({
    text,
    bounds,
  }));
  jest.mocked(executeLocal).mockResolvedValueOnce({ text: '', lines, tables });
  const result = await extractText('/page.png', { includeTables: true });
  expect(result.tables?.[0].rows[1].map((i) => result.lines[i].text)).toEqual([
    'Milk',
    '2',
  ]);
  expect(executeLocal).toHaveBeenCalledWith(
    expect.objectContaining({ includeTables: true }),
  );
  await expect(
    extractText('/page.png', { provider: 'platform', includeTables: true }),
  ).rejects.toThrow('SDK provider');
  expect(mockNative.extractText).not.toHaveBeenCalled();
});
