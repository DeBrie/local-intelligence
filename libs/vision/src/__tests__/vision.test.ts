import { classifyImage, detectObjects } from '../index';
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
