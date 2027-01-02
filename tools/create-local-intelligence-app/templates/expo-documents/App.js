import React, { useState } from 'react';
import { Button, Text, TextInput } from 'react-native';
import { useDocument } from '@local-intelligence/core';

export default function App({ ai }) {
  const doc = useDocument(ai);
  const [page, setPage] = useState('The renewal fee is £450.');
  const [question, setQuestion] = useState('What is the renewal fee?');
  const [submitted, setSubmitted] = useState('');
  const busy = ['indexing', 'asking', 'extracting'].includes(doc.status);
  const input = {
    padding: 14,
    backgroundColor: 'white',
    borderRadius: 8,
    fontSize: 17,
  };
  return (
    <>
      <Text style={{ fontWeight: '700', fontSize: 28 }}>
        Review a sample contract
      </Text>
      <Text>
        Use sample text only. Approved pages are saved on this device.
      </Text>
      <Text>Page 2</Text>
      <TextInput
        style={input}
        multiline
        value={page}
        editable={!busy}
        onChangeText={(value) => {
          setPage(value);
          doc.reset();
        }}
      />
      <Button
        title="Review pages"
        disabled={busy}
        onPress={() => doc.fromPages('example', ['Service agreement', page])}
      />
      {doc.review && (
        <>
          <Text>{doc.review.pages.join('\n')}</Text>
          <Button
            title="Approve and index"
            disabled={busy}
            onPress={() => doc.index()}
          />
        </>
      )}
      {doc.status === 'ready' && (
        <>
          <TextInput
            style={input}
            value={question}
            onChangeText={setQuestion}
          />
          <Button
            title="Ask offline"
            disabled={!question.trim()}
            onPress={() => {
              setSubmitted(question);
              return doc.ask(question);
            }}
          />
        </>
      )}
      {doc.result && submitted === question && (
        <Text selectable>
          {doc.result.answer
            ? doc.result.answer +
              ' · Page ' +
              doc.result.citations[0].metadata.page
            : 'No supporting quote found.'}
        </Text>
      )}
      <Text>{doc.error?.message ?? doc.status}</Text>
    </>
  );
}
