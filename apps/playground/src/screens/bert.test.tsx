import React from 'react';
import { fireEvent, render } from '@testing-library/react-native';
import * as pii from '@local-intelligence/pii';
import * as sentiment from '@local-intelligence/sentiment';
import { PIIDemoScreen } from './PIIDemoScreen';
import { SentimentDemoScreen } from './SentimentDemoScreen';

jest.mock('@react-navigation/native', () => ({
  useFocusEffect: (fn: () => void) =>
    jest.requireActual('react').useEffect(fn, [fn]),
  useNavigation: () => ({ navigate: jest.fn() }),
}));
jest.mock('@react-navigation/elements', () => ({ useHeaderHeight: () => 56 }));
jest.mock('react-native-safe-area-context', () => ({
  useSafeAreaInsets: () => ({ bottom: 0 }),
}));
jest.mock('react-native-svg', () => ({
  __esModule: true,
  default: 'Svg',
  Path: 'Path',
}));
jest.mock('@local-intelligence/core', () => ({
  initialize: jest.fn(),
  getModelStatus: jest.fn().mockResolvedValue({ state: 'not_downloaded' }),
  models: jest.fn().mockResolvedValue(
    ['pii', 'sentiment'].map((operation) => ({
      id: operation,
      name: operation,
      operation,
      isDefault: true,
      sizeBytes: 123000000,
    })),
  ),
}));
jest.mock('@local-intelligence/pii', () => ({
  DEFAULT_ENABLED_TYPES: ['person'],
  prepareModel: jest.fn(),
  isReady: () => false,
  detectEntities: jest.fn(),
  redact: jest.fn(),
}));
jest.mock('@local-intelligence/sentiment', () => ({
  prepareModel: jest.fn(),
  isReady: () => false,
  analyze: jest.fn(),
}));

it('prepares on demand and keeps original matches out of redacted results', async () => {
  const view = render(<PIIDemoScreen />);
  expect(await view.findByText('123.0 MB on first use')).toBeTruthy();
  expect(pii.prepareModel).not.toHaveBeenCalled();
  const entity = {
    type: 'person' as const,
    text: 'Jane',
    startIndex: 0,
    endIndex: 4,
    confidence: 0.98,
  };
  jest.mocked(pii.detectEntities).mockResolvedValue([entity]);
  jest
    .mocked(pii.redact)
    .mockResolvedValue({
      originalText: 'Jane',
      redactedText: '****',
      entities: [entity],
      processingTimeMs: 3,
    });
  fireEvent.changeText(view.getByLabelText('Text to check'), 'Jane');
  fireEvent.press(view.getByText('Detect'));
  expect(await view.findByText('Jane')).toBeTruthy();
  fireEvent.press(view.getByText('Redact'));
  expect(await view.findByText('****')).toBeTruthy();
  expect(view.queryByText('Jane')).toBeNull();
  expect(pii.prepareModel).toHaveBeenCalledWith(
    expect.objectContaining({ autoDownload: true }),
    expect.any(Function),
  );
  fireEvent.press(view.getByText('Delivery'));
  expect(view.queryByText('****')).toBeNull();
});

it('retries failed preparation and presents neutral as a threshold decision', async () => {
  const view = render(<SentimentDemoScreen />);
  expect(await view.findByText('123.0 MB on first use')).toBeTruthy();
  expect(sentiment.prepareModel).not.toHaveBeenCalled();
  jest
    .mocked(sentiment.prepareModel)
    .mockRejectedValueOnce(new Error('Offline'));
  fireEvent.press(view.getByText('Analyze sentiment'));
  expect(await view.findByText('Offline')).toBeTruthy();
  expect(sentiment.analyze).not.toHaveBeenCalled();
  jest.mocked(sentiment.analyze).mockResolvedValue({
    text: 'Mixed',
    label: 'neutral',
    confidence: 0.53,
    scores: { positive: 0.53, negative: 0.47, neutral: 0 },
    processingTimeMs: 2,
  });
  fireEvent.press(view.getByText('Analyze sentiment'));
  expect(await view.findByText('Neutral')).toBeTruthy();
  expect(view.getByText('Positive 53.0%')).toBeTruthy();
  expect(view.getByText(/Neither score reached 70%/)).toBeTruthy();
  fireEvent.changeText(view.getByLabelText('Review'), 'New input');
  expect(view.queryByText('Neutral')).toBeNull();
});
