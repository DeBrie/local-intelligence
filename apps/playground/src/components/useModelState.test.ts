import { act, renderHook, waitFor } from '@testing-library/react-native';
import { useModelState } from './useModelState';
import { getModelStatus } from '@local-intelligence/core';

jest.mock('@local-intelligence/core', () => ({
  getModelStatus: jest.fn(),
  cancelDownload: jest.fn().mockResolvedValue(true),
  isReady: () => true,
}));

it('distinguishes a downloaded file from a loaded model', async () => {
  jest
    .mocked(getModelStatus)
    .mockResolvedValue({ state: 'ready', sizeBytes: 42, path: 'sample.onnx' });
  const options = {
    modelId: 'sample',
    onInitialize: jest.fn().mockResolvedValue(undefined),
    getIsModelReady: async () => false,
  };
  const { result } = renderHook(() => useModelState(options));
  await waitFor(() => expect(result.current.isLoading).toBe(false));
  expect(result.current.state).toMatchObject({
    diskSizeBytes: 42,
    activityState: 'not_initialized',
  });
  await act(async () => result.current.handleInitialize());
  expect(result.current.state.activityState).toBe('initialized');
});

it('refreshes disk state on cancellation', async () => {
  jest
    .mocked(getModelStatus)
    .mockResolvedValueOnce({ state: 'downloading', progress: 0.25 })
    .mockResolvedValue({ state: 'not_downloaded' });
  const { result } = renderHook(() =>
    useModelState({ modelId: 'sample', onInitialize: jest.fn() }),
  );
  await waitFor(() => expect(result.current.state.downloadProgress).toBe(25));
  await act(async () => result.current.handleCancelDownload());
  expect(result.current.state).toMatchObject({
    isDownloading: false,
    downloadState: 'not_downloaded',
    downloadProgress: 0,
  });
});
