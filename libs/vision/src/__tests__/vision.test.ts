import {
  classifyImage,
  segmentImage,
  detectObjects,
  embedImage,
  embedImageQuery,
} from '../index';
import { prepareDefaultModel, executeLocal } from '@local-intelligence/core';
const mockNative = { classifyImage: jest.fn(), detectObjects: jest.fn() };
jest.mock('@local-intelligence/core', () => ({
  initialize: jest.fn(),
  prepareDefaultModel: jest.fn(async (op) => '/cache/' + op),
  executeLocal: jest.fn(),
}));
jest.mock('react-native', () => ({
  Platform: { OS: 'ios' },
  TurboModuleRegistry: { getEnforcing: () => mockNative },
}));

beforeEach(() => jest.clearAllMocks());

it('selects separate models for classification and detection', async () => {
  await classifyImage('/image.jpg');
  await detectObjects('/image.jpg');
  for (const op of ['vision.classify', 'vision.detect']) {
    expect(prepareDefaultModel).toHaveBeenCalledWith(op);
    expect(executeLocal).toHaveBeenCalledWith({
      op,
      imagePath: '/image.jpg',
      modelPath: '/cache/' + op,
    });
  }
  expect(mockNative.classifyImage).not.toHaveBeenCalled();
  expect(mockNative.detectObjects).not.toHaveBeenCalled();
});

it('uses the system classifier and a separate local detector on iOS', async () => {
  await classifyImage('/image.jpg', { provider: 'platform' });
  expect(mockNative.classifyImage).toHaveBeenCalledWith('/image.jpg');
  await expect(
    detectObjects('/image.jpg', { provider: 'platform' }),
  ).rejects.toThrow('detector');
  await detectObjects('/image.jpg', { modelPath: '/detector.mlmodelc' });
  expect(mockNative.detectObjects).toHaveBeenCalledTimes(1);
  expect(mockNative.detectObjects).toHaveBeenCalledWith(
    '/image.jpg',
    '/detector.mlmodelc',
  );
  expect(prepareDefaultModel).not.toHaveBeenCalled();
});

it('uses the installed CLIP pair for image and text vectors', async () => {
  const image = { modelRoot: '/models', intraOpNumThreads: 2 };
  const query = { modelPath: '/models/clip' };
  jest
    .mocked(executeLocal)
    .mockResolvedValueOnce([1, 0])
    .mockResolvedValueOnce([0, 1]);
  await expect(embedImage('/photo.jpg', image)).resolves.toEqual([1, 0]);
  await expect(embedImageQuery('a dog', query)).resolves.toEqual([0, 1]);
  expect(executeLocal).toHaveBeenCalledWith({
    ...image,
    op: 'vision.embed',
    imagePath: '/photo.jpg',
  });
  expect(executeLocal).toHaveBeenCalledWith({
    ...query,
    op: 'vision.embed',
    text: 'a dog',
  });
  expect(prepareDefaultModel).not.toHaveBeenCalled();
});

it('rejects invalid paths and empty image queries before inference', async () => {
  await expect(
    embedImage('photo.jpg', { modelRoot: '/models' }),
  ).rejects.toThrow('image path');
  await expect(embedImage('/photo.jpg', { modelPath: 'clip' })).rejects.toThrow(
    'model path',
  );
  await expect(embedImageQuery('  ', { modelRoot: '/models' })).rejects.toThrow(
    'query',
  );
  expect(executeLocal).not.toHaveBeenCalled();
});

it('requires a local SegFormer directory and an image', async () => {
  const options = { modelPath: '/models/ade' };
  await segmentImage('/image.jpg', options);
  expect(executeLocal).toHaveBeenCalledWith({
    op: 'vision.segment',
    imagePath: '/image.jpg',
    ...options,
  });
  await expect(
    segmentImage('/image.jpg', { modelPath: 'remote' }),
  ).rejects.toThrow('model path');
  await expect(
    segmentImage('https://example.org/image', options),
  ).rejects.toThrow('image path');
  expect(prepareDefaultModel).not.toHaveBeenCalled();
});
