import { executeLocal } from '@local-intelligence/core';
import { redactLocal } from '../LocalIntelligencePII';

jest.mock('@local-intelligence/core', () => ({
  createFeatureModel: jest.fn(() => ({})),
  executeLocal: jest.fn(),
}));
jest.mock('react-native', () => ({
  NativeModules: {},
  Platform: { select: () => '' },
}));

it('uses the SDK without initializing or emitting original text in a redaction event', async () => {
  const text = 'Call 555-123-4567';
  const options = { modelRoot: '/models', piiProtection: 'enhanced' } as const;
  const masked = { redactedText: 'Call [REDACTED]', redactions: 1 };
  jest.mocked(executeLocal).mockResolvedValueOnce(masked);
  await expect(redactLocal(text, options)).resolves.toEqual(masked);
  expect(executeLocal).toHaveBeenCalledWith({
    ...options,
    op: 'pii.redact',
    text,
  });
  await expect(redactLocal(text, { modelRoot: '' })).rejects.toThrow(
    'model root',
  );
  jest.mocked(executeLocal).mockRejectedValueOnce(new Error('scan failed'));
  await expect(redactLocal(text, options)).rejects.toThrow('scan failed');
});

it('passes the contract preset and literal protection terms to the shared SDK', async () => {
  const text = 'Contract expires on 30 June 2027. Reference: Zeta+616';
  const options = {
    modelRoot: '/models',
    piiProtection: 'contract',
    piiEntityModelPath: '/models/private-spans.bin',
    piiEntityMode: 'highRecall',
    redactTerms: ['Zeta+616'],
  } as const;
  const result = {
    redactedText: 'Contract expires on 30 June 2027. Reference: [REDACTED]',
    redactions: 1,
  };
  jest.mocked(executeLocal).mockResolvedValueOnce(result);
  await expect(redactLocal(text, options)).resolves.toEqual(result);
  expect(executeLocal).toHaveBeenLastCalledWith({
    ...options,
    op: 'pii.redact',
    text,
  });
});

it('forwards business retention only when explicitly requested', async () => {
  const text = 'Delivery window: 08:30. Badge: X-411';
  const options = {
    modelRoot: '/models',
    piiProtection: 'business',
    redactFields: ['Badge'],
  } as const;
  const masked = {
    redactedText: 'Delivery window: 08:30. Badge: [REDACTED]',
    redactions: 1,
  };
  jest.mocked(executeLocal).mockResolvedValueOnce(masked);
  await expect(redactLocal(text, options)).resolves.toEqual(masked);
  expect(executeLocal).toHaveBeenLastCalledWith({
    ...options,
    op: 'pii.redact',
    text,
  });
});
