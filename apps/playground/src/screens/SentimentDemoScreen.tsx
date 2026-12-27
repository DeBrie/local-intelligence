import React, { useState } from 'react';
import { Text, View } from 'react-native';
import { analyze, type SentimentResult } from '@local-intelligence/sentiment';
import { Action, Demo, Input, Panel, s } from '../demos/ui';
import { Statistics, useBertDemo } from './bert';

const samples: [string, string][] = [
  [
    'Positive',
    'I absolutely love this product! It exceeded all my expectations.',
  ],
  [
    'Negative',
    'This is the worst experience I have ever had. Completely disappointed.',
  ],
  ['Weather', 'The weather today is cloudy with a chance of rain.'],
  ['Mixed', 'Great customer service but the product quality could be better.'],
  ['Purchase', 'I am so happy with my purchase! Highly recommend to everyone.'],
  ['Quality', 'Terrible quality, broke after one day. Never buying again.'],
];

export function SentimentDemoScreen() {
  const [text, setText] = useState(samples[0][1]);
  const job = useBertDemo<SentimentResult>('sentiment');
  const result = job.result;

  return (
    <Demo icon="sentiment" model={job.name} detail={job.detail}>
      <Input
        label="Review"
        value={text}
        busy={job.busy}
        choices={samples}
        maxLength={null}
        onChange={(v) => {
          job.reset();
          setText(v);
        }}
      />
      {job.controls}
      <Action
        label="Analyze sentiment"
        busy={job.busy}
        error={job.error}
        disabled={!text.trim()}
        run={() => job.run(() => analyze(text))}
      />
      {result && (
        <Panel title="Sentiment">
          <Text style={s.answer}>
            {result.label[0].toUpperCase() + result.label.slice(1)}
          </Text>
          <View
            style={{
              flexDirection: 'row',
              height: 9,
              borderRadius: 5,
              overflow: 'hidden',
            }}
          >
            <View
              style={{
                flex: result.scores.positive,
                backgroundColor: '#17725b',
              }}
            />
            <View
              style={{
                flex: result.scores.negative,
                backgroundColor: '#b13545',
              }}
            />
          </View>
          <View style={s.chips}>
            <Text style={s.score}>
              Positive {(result.scores.positive * 100).toFixed(1)}%
            </Text>
            <Text style={s.error}>
              Negative {(result.scores.negative * 100).toFixed(1)}%
            </Text>
          </View>
          <Text style={s.note}>
            {result.label === 'neutral'
              ? 'Neither score reached 70%, so this review is labeled neutral.'
              : 'The higher score determines the label when it reaches 70%.'}
          </Text>
          <Text style={s.note}>{result.processingTimeMs.toFixed(1)} ms</Text>
        </Panel>
      )}
      <Statistics op="sentiment" busy={job.busy} />
    </Demo>
  );
}
