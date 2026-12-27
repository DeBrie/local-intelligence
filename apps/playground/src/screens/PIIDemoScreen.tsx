import React, { useState } from 'react';
import { Text, View } from 'react-native';
import {
  detectEntities,
  redact,
  type PIIEntity,
} from '@local-intelligence/pii';
import { Action, Demo, Input, Panel, s } from '../demos/ui';
import { Chip, Statistics, useBertDemo } from './bert';

const samples: [string, string][] = [
  [
    'Contact',
    'Contact John Smith at john.smith@example.com or call 555-123-4567.',
  ],
  ['IDs', 'My SSN is 123-45-6789 and my credit card is 4111-1111-1111-1111.'],
  ['Delivery', 'Send the package to Jane Doe at 123 Main Street, New York.'],
  ['Meeting', 'Meeting with Dr. Sarah Johnson from Acme Corporation tomorrow.'],
];

export function PIIDemoScreen() {
  const [text, setText] = useState(samples[0][1]);
  const [showValues, setShowValues] = useState(false);
  const job = useBertDemo<{
    entities: PIIEntity[];
    redactedText?: string;
    processingTimeMs?: number;
  }>('pii');
  const disabled = !text.trim();
  const result = job.result;

  return (
    <Demo icon="pii" model={job.name} detail={job.detail}>
      <Input
        label="Text to check"
        value={text}
        busy={job.busy}
        maxLength={null}
        choices={samples}
        onChange={(v) => {
          job.reset();
          setShowValues(false);
          setText(v);
        }}
      />
      <View style={s.chips}>
        {job.controls}
        <View style={s.grow} />
        <Chip
          label="Detect"
          disabled={disabled || job.busy}
          run={() => {
            setShowValues(true);
            void job.run(async () => ({
              entities: await detectEntities(text),
            }));
          }}
        />
      </View>
      <Action
        label="Redact"
        busy={job.busy}
        error={job.error}
        disabled={disabled}
        run={() => {
          setShowValues(false);
          void job.run(() => redact(text));
        }}
      />
      {result?.redactedText !== undefined && (
        <Panel title="Redacted text">
          <Text selectable style={s.body}>
            {result.redactedText}
          </Text>
          <Text style={s.note}>
            Review before sharing. Detection can miss personal information.
          </Text>
        </Panel>
      )}
      {result && (
        <Panel
          title={
            result.entities.length
              ? 'Matches · ' + result.entities.length
              : 'No matches detected'
          }
        >
          {result.entities.map((entity) => (
            <View
              key={entity.startIndex + '-' + entity.endIndex + entity.type}
              style={s.line}
            >
              <View style={s.row}>
                <Text style={[s.label, s.grow]}>
                  {entity.type.replace(/_/g, ' ')}
                </Text>
                <Text style={s.score}>
                  {Math.round(entity.confidence * 100)}%
                </Text>
              </View>
              <Text style={s.body}>
                {showValues
                  ? entity.text
                  : 'UTF-16 positions ' +
                    (entity.startIndex + 1) +
                    '–' +
                    entity.endIndex}
              </Text>
            </View>
          ))}
          {result.processingTimeMs !== undefined && (
            <Text style={s.note}>{result.processingTimeMs.toFixed(1)} ms</Text>
          )}
        </Panel>
      )}
      <Statistics op="pii" busy={job.busy} />
    </Demo>
  );
}
