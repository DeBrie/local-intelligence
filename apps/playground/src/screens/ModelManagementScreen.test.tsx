import React from 'react';
import { Alert } from 'react-native';
import { act, fireEvent, render } from '@testing-library/react-native';
import {
  deleteModel,
  downloadModel,
  executeLocal,
  getModelStatus,
  models,
  verifyCachedModel,
} from '@local-intelligence/core';
import * as pii from '@local-intelligence/pii';
import { prepareBert } from './bert';
import { ModelManagementScreen } from './ModelManagementScreen';

jest.mock('./bert', () => ({ prepareBert: jest.fn() }));
jest.mock('../demos/ui', () => ({ s: {} }));
jest.mock('@local-intelligence/sentiment', () => ({}));
jest.mock('@local-intelligence/pii', () => ({
  getModelStatus: jest.fn(),
  unloadModel: jest.fn(),
}));
jest.mock('@local-intelligence/semantic-search', () => ({}));
jest.mock('@local-intelligence/core', () => ({
  initialize: jest.fn(),
  getCacheSize: jest.fn().mockResolvedValue(0),
  models: jest.fn().mockResolvedValue([
    {
      id: 'translator',
      operation: 'translate',
      name: 'Translator',
      source: 'cdn',
      platform: 'portable',
      sizeBytes: 12000000,
      format: 'onnx',
      isDefault: true,
    },
    { id: 'external', source: 'huggingface', platform: 'portable' },
    { id: 'android-only', source: 'cdn', platform: 'android' },
  ]),
  getModelStatus: jest.fn(),
  downloadModel: jest.fn(),
  verifyCachedModel: jest.fn(),
  deleteModel: jest.fn(),
  executeLocal: jest.fn(),
}));

const installed = {
  state: 'ready',
  sizeBytes: 12000000,
  path: '/models/translator.model',
} as const;

beforeEach(() => {
  jest.clearAllMocks();
  jest.mocked(getModelStatus).mockResolvedValue(installed);
});
afterEach(() => jest.restoreAllMocks());

it('downloads a compatible model only when asked', async () => {
  const status = jest.mocked(getModelStatus);
  status.mockResolvedValue({ state: 'not_downloaded' });
  const view = render(<ModelManagementScreen />);
  const download = await view.findByText('Download');
  expect(status).toHaveBeenCalledTimes(1);
  expect(downloadModel).not.toHaveBeenCalled();
  status.mockResolvedValue(installed);
  jest.mocked(downloadModel).mockResolvedValue(installed.path);
  fireEvent.press(download);
  expect(await view.findByText('Available offline')).toBeTruthy();
  expect(downloadModel).toHaveBeenCalledWith(
    'translator',
    expect.any(Function),
  );
});

it('shows verification errors and lets the user retry', async () => {
  const view = render(<ModelManagementScreen />);
  jest
    .mocked(verifyCachedModel)
    .mockRejectedValueOnce(new Error('MODEL_INTEGRITY'))
    .mockResolvedValue(true);
  fireEvent.press(await view.findByText('Verify'));
  expect(await view.findByText('MODEL_INTEGRITY')).toBeTruthy();
  fireEvent.press(await view.findByText('Verify'));
  expect(
    await view.findByText('Verified against the SDK catalog'),
  ).toBeTruthy();
  expect(verifyCachedModel).toHaveBeenCalledWith('translator');
});

it('releases idle sessions without deleting installed models', async () => {
  const view = render(<ModelManagementScreen />);
  await view.findByText('Available offline');
  jest.mocked(executeLocal).mockResolvedValue(true);
  fireEvent.press(view.getByText('Release idle sessions'));
  expect(await view.findByText('Released idle SDK sessions')).toBeTruthy();
  expect(executeLocal).toHaveBeenCalledWith({ op: 'unload' });
  expect(deleteModel).not.toHaveBeenCalled();
  expect(view.getByText('Available offline')).toBeTruthy();
});

it('waits for destructive confirmation before deleting an installed model', async () => {
  const confirm = jest
    .spyOn(Alert, 'alert')
    .mockImplementation(() => undefined);
  const view = render(<ModelManagementScreen />);
  fireEvent.press(await view.findByText('Delete'));
  expect(confirm).toHaveBeenCalledTimes(1);
  expect(deleteModel).not.toHaveBeenCalled();
  jest.mocked(getModelStatus).mockResolvedValue({ state: 'not_downloaded' });
  jest.mocked(deleteModel).mockResolvedValue(true);
  act(() =>
    confirm.mock.calls[0][2]
      ?.find((button) => button.style === 'destructive')
      ?.onPress?.(),
  );
  expect(await view.findByText('Removed from disk')).toBeTruthy();
  expect(deleteModel).toHaveBeenCalledWith('translator');
  expect(view.getByText('Download')).toBeTruthy();
});

it('loads and releases an installed PII model without deleting or downloading it', async () => {
  const id = 'bert-small-pii';
  (models as jest.Mock).mockResolvedValueOnce([
    {
      id,
      name: 'PII',
      operation: 'pii',
      source: 'cdn',
      platform: 'portable',
      format: 'onnx',
      sizeBytes: 114000000,
      isDefault: true,
    },
  ]);
  jest.mocked(getModelStatus).mockResolvedValue({
    state: 'ready',
    sizeBytes: 114000000,
    path: '/models/pii.onnx',
  });
  const idle = {
    modelId: id,
    status: 'not_ready' as const,
    isModelReady: false,
  };
  jest
    .mocked(pii.getModelStatus)
    .mockResolvedValueOnce(idle)
    .mockResolvedValueOnce({ modelId: id, status: 'ready', isModelReady: true })
    .mockResolvedValue(idle);
  jest.mocked(pii.unloadModel).mockResolvedValue(true);
  const view = render(<ModelManagementScreen />);
  fireEvent.press(await view.findByText('Load'));
  expect(prepareBert).toHaveBeenCalledWith('pii', false);
  fireEvent.press(await view.findByText('Unload'));
  expect(await view.findByText('Released from memory')).toBeTruthy();
  expect(pii.unloadModel).toHaveBeenCalledTimes(1);
  expect(view.getByText('Available offline')).toBeTruthy();
  expect(downloadModel).not.toHaveBeenCalled();
  expect(deleteModel).not.toHaveBeenCalled();
});
