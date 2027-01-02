import React, { useEffect, useRef, useState } from 'react';
import { Button, Text, TextInput } from 'react-native';
import { useChat } from '@local-intelligence/chat';

export default function App({ ai }) {
  const chat = useChat();
  const [prompt, setPrompt] = useState('What is the capital of France?');
  const [progress, setProgress] = useState('');
  const [model, setModel] = useState(null);
  const active = useRef(null);
  useEffect(
    () => () => {
      active.current?.abort();
      active.current = null;
    },
    [],
  );
  async function prepare() {
    if (active.current) return;
    const controller = new AbortController();
    active.current = controller;
    setProgress('Checking device…');
    try {
      const [installed] = await ai.setup(await ai.selectChat(), {
        signal: controller.signal,
        onProgress: ({ stage, bytesDownloaded, totalBytes }) =>
          setProgress(
            stage +
              ' ' +
              Math.round((100 * bytesDownloaded) / totalBytes) +
              '%',
          ),
      });
      if (!controller.signal.aborted) setModel(installed.path);
    } catch (error) {
      if (active.current === controller)
        setProgress(
          controller.signal.aborted
            ? 'Stopped. Tap prepare to retry.'
            : error.message,
        );
    } finally {
      active.current = null;
    }
  }
  return (
    <>
      <Text style={{ fontWeight: '700', fontSize: 28 }}>On-device chat</Text>
      <Text>
        {model
          ? 'Model ready. You can disconnect now.'
          : 'Prepare a local model (up to 200 MB). Later runs reuse it.'}
      </Text>
      {!model && (
        <Button
          title={active.current ? 'Stop download' : 'Prepare model'}
          onPress={() => (active.current ? active.current.abort() : prepare())}
        />
      )}
      <Text>{progress}</Text>
      <TextInput
        style={{
          padding: 14,
          backgroundColor: 'white',
          borderRadius: 8,
          fontSize: 17,
        }}
        value={prompt}
        onChangeText={setPrompt}
      />
      {chat.status === 'generating' ? (
        <Button title="Stop" onPress={chat.cancel} />
      ) : (
        <Button
          title="Send"
          disabled={!model || !prompt.trim()}
          onPress={() =>
            chat.send(prompt, {
              provider: 'sdk',
              modelPath: model,
              maxTokens: 64,
            })
          }
        />
      )}
      <Text selectable style={{ fontSize: 18, lineHeight: 26 }}>
        {chat.error?.message ?? chat.text}
      </Text>
    </>
  );
}
