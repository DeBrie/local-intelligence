import React, { useState } from 'react';
import { Text } from 'react-native';
import { generate } from '@local-intelligence/chat';
import { translate } from '@local-intelligence/translation';
import { initialize } from '@local-intelligence/core';
import { speak, stop } from '@local-intelligence/speech';
import { Action, Demo, Input, Panel, s, useDemo } from './ui';

export function ChatDemo() {
  const [prompt, setPrompt] = useState('What is the capital of France?');
  const job = useDemo<string>();
  return (
    <Demo
      icon="chat"
      model="SmolLM2 · 135M"
      detail="Streaming text · 139 MB on first use"
    >
      <Input
        label="Prompt"
        value={prompt}
        busy={job.busy}
        onChange={(v) => {
          job.reset();
          setPrompt(v);
        }}
        choices={[
          ['Geography', 'What is the capital of France?'],
          ['Science', 'Why is the sky blue?'],
          ['Story', 'Write a short story about a lost robot.'],
        ]}
      />
      <Action
        label="Generate reply"
        busy={job.busy}
        error={job.error}
        stop={job.stop}
        disabled={!prompt.trim()}
        run={() =>
          job.run((signal, emit) => {
            let reply = '';
            return generate(prompt.trim(), {
              signal,
              onDelta: (delta) => {
                reply += delta;
                emit(reply);
              },
            });
          })
        }
      />
      {job.result ? (
        <Panel title="Reply">
          <Text selectable style={s.body}>
            {job.result}
          </Text>
        </Panel>
      ) : (
        <Text style={s.note}>
          Each prompt starts a new conversation. Stop generation to keep a
          partial reply.
        </Text>
      )}
    </Demo>
  );
}

export function TranslationDemo() {
  const [text, setText] = useState('Where is the train station?');
  const job = useDemo<string>();
  return (
    <Demo
      icon="translation"
      model="OPUS-MT"
      detail="English to Spanish · 116 MB on first use"
    >
      <Input
        label="English"
        value={text}
        busy={job.busy}
        onChange={(v) => {
          job.reset();
          setText(v);
        }}
        choices={[
          ['Travel', 'Where is the train station?'],
          ['Dining', 'A table for two, please.'],
          ['Greeting', 'Good morning, how are you?'],
        ]}
      />
      <Action
        label="Translate to Spanish"
        busy={job.busy}
        error={job.error}
        disabled={!text.trim()}
        run={() =>
          job.run(() => translate(text.trim(), { source: 'en', target: 'es' }))
        }
      />
      {job.result && (
        <Panel title="Spanish">
          <Text selectable style={s.answer}>
            {job.result}
          </Text>
        </Panel>
      )}
      <Text style={s.note}>
        The model stays on this device for offline translations.
      </Text>
    </Demo>
  );
}

export function SpeechDemo() {
  const [text, setText] = useState(
    'The next train to Brighton leaves from platform six. Please have your ticket ready.',
  );
  const job = useDemo<string>();
  return (
    <Demo
      icon="speech"
      model="System voice"
      detail="US English · Offline playback"
    >
      <Input
        label="Text to speak"
        value={text}
        busy={job.busy}
        onChange={(v) => {
          job.reset();
          setText(v);
        }}
        choices={[
          ['Welcome', 'Welcome to Local Intelligence.'],
          [
            'Announcement',
            'The next train to Brighton leaves from platform six. Please have your ticket ready.',
          ],
        ]}
      />
      <Action
        label="Speak aloud"
        busy={job.busy}
        error={job.error}
        disabled={!text.trim()}
        stop={job.stop}
        run={() =>
          job.run(async (signal) => {
            await initialize();
            if (signal.aborted) return '';
            const interrupt = () => {
              void stop().catch(() => undefined);
            };
            signal.addEventListener('abort', interrupt);
            try {
              await speak(text.trim(), { language: 'en-US' });
              return 'Playback finished';
            } finally {
              signal.removeEventListener('abort', interrupt);
            }
          })
        }
      />
      <Panel title="Playback">
        <Text style={s.answer}>
          {job.busy
            ? 'Speaking…'
            : job.stopped
              ? 'Playback stopped'
              : (job.result ??
                (job.error ? 'Voice unavailable' : 'Ready to play'))}
        </Text>
        <Text style={s.note}>
          {text.trim().split(/\s+/).filter(Boolean).length} words · en-US
        </Text>
      </Panel>
      <Text style={s.note}>
        This demo uses an installed English voice. If playback fails, check your
        device’s offline speech settings.
      </Text>
    </Demo>
  );
}
