import React, { useEffect, useState } from 'react';
import { registerRootComponent } from 'expo';
import { documentDirectory } from 'expo-file-system';
import { SafeAreaView, ScrollView, Text } from 'react-native';
import { LocalAI } from '@local-intelligence/core';
import App from './App';

function Root() {
  const [ai, setClient] = useState(null);
  const [error, setError] = useState(null);
  useEffect(() => {
    let mounted = true;
    async function start() {
      if (!documentDirectory) throw new Error('App storage is unavailable');
      const root = decodeURIComponent(
        documentDirectory.replace(/^file:\/\//, ''),
      );
      const client = await LocalAI.create({
        modelRoot: root + 'models',
        databasePath: root + 'sample.sqlite',
        maxDownloadBytes: 200000000,
        offline: false,
      });
      if (mounted) setClient(client);
    }
    start().catch((e) => {
      if (mounted) setError(e.message);
    });
    return () => {
      mounted = false;
    };
  }, []);
  return (
    <SafeAreaView style={{ flex: 1, backgroundColor: '#f6f7fa' }}>
      <ScrollView
        contentContainerStyle={{ padding: 24, gap: 16 }}
        keyboardShouldPersistTaps="handled"
      >
        {ai ? (
          <App ai={ai} />
        ) : (
          <Text>{error ?? 'Opening local storage…'}</Text>
        )}
      </ScrollView>
    </SafeAreaView>
  );
}

registerRootComponent(Root);
