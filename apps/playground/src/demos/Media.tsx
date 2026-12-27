import { Rag, type Answer } from '@local-intelligence/rag';
import React, { useContext, useState } from 'react';
import { Image, StyleSheet, Text, View } from 'react-native';
import {
  extractText,
  type OcrResult,
  type TextLine,
} from '@local-intelligence/ocr';
import {
  classifyImage,
  detectObjects,
  type DetectedObject,
  type ImageLabel,
} from '@local-intelligence/vision';
import { transcribe, type Transcript } from '@local-intelligence/transcription';
import { Action, Demo, Input, Panel, Samples, s, useDemo } from './ui';

function SampleImage({
  path,
  ratio,
  boxes,
  description,
}: {
  path: string;
  ratio: number;
  boxes: TextLine['bounds'][];
  description: string;
}) {
  return (
    <View style={{ aspectRatio: ratio, overflow: 'hidden', borderRadius: 12 }}>
      <Image
        source={{ uri: 'file://' + path }}
        accessibilityLabel={description}
        style={StyleSheet.absoluteFill}
      />
      {boxes.map(({ x, y, width, height }, i) => (
        <View
          key={i}
          style={{
            position: 'absolute',
            top: (y * 100 + '%') as `${number}%`,
            left: (x * 100 + '%') as `${number}%`,
            width: (width * 100 + '%') as `${number}%`,
            height: (height * 100 + '%') as `${number}%`,
            borderColor: '#5c47ed',
            borderWidth: 2,
            borderRadius: 4,
          }}
        />
      ))}
    </View>
  );
}

const missing =
  'Sample files unavailable. Rebuild the native app to install them.';
export function OcrDemo() {
  const dir = useContext(Samples);
  const path = dir + '/ticket.png';
  const job = useDemo<OcrResult>();
  return (
    <Demo
      icon="ocr"
      model="PP-OCRv4"
      detail="Text recognition · 16 MB on first use"
    >
      {dir && (
        <SampleImage
          path={path}
          ratio={900 / 480}
          description="Sample railway ticket"
          boxes={job.result?.lines.map((l) => l.bounds) ?? []}
        />
      )}
      <Action
        label="Read ticket"
        busy={job.busy}
        error={dir ? job.error : missing}
        disabled={!dir}
        run={() => job.run(() => extractText(path))}
      />
      {job.result && (
        <Panel title={`Recognized text · ${job.result.lines.length} lines`}>
          <Text selectable style={s.body}>
            {job.result.text || 'No text detected.'}
          </Text>
        </Panel>
      )}
      <Text style={s.note}>
        The outlines mark the lines detected in the ticket image.
      </Text>
    </Demo>
  );
}

export function VisionDemo() {
  const dir = useContext(Samples);
  const path = dir + '/retriever.jpg';
  const job = useDemo<{ labels: ImageLabel[]; objects: DetectedObject[] }>();
  return (
    <Demo
      icon="vision"
      model="MobileNet V2 + YOLOX"
      detail="Image analysis · 50 MB on first use"
    >
      {dir && (
        <SampleImage
          path={path}
          ratio={1.5}
          description="Golden retriever sitting on grass"
          boxes={job.result?.objects.map((o) => o.bounds) ?? []}
        />
      )}
      <Action
        label="Classify and detect"
        busy={job.busy}
        disabled={!dir}
        error={dir ? job.error : missing}
        run={() =>
          job.run(async () => ({
            labels: await classifyImage(path),
            objects: await detectObjects(path),
          }))
        }
      />
      {job.result && (
        <>
          <Panel title="Image classification">
            {job.result.labels.slice(0, 3).map((label) => (
              <Score key={label.label} {...label} />
            ))}
            {!job.result.labels.length && (
              <Text style={s.note}>No labels returned.</Text>
            )}
          </Panel>
          <Panel title="Detected objects">
            {job.result.objects.map((object, i) => (
              <Score key={i} {...object.labels[0]} />
            ))}
            {!job.result.objects.length && (
              <Text style={s.note}>No objects detected.</Text>
            )}
          </Panel>
        </>
      )}
    </Demo>
  );
}

function Score({ label, confidence }: ImageLabel) {
  return (
    <View style={s.row}>
      <Text style={[s.body, s.grow]}>{label}</Text>
      <Text style={s.score}>{(confidence * 100).toFixed(2)}%</Text>
    </View>
  );
}

export function TranscriptionDemo() {
  const dir = useContext(Samples);
  const job = useDemo<Transcript>();
  return (
    <Demo
      icon="transcription"
      model="Wav2Vec2"
      detail="English audio · 95 MB on first use"
    >
      <Panel title="Audio sample">
        <Text style={s.body}>announcement.wav</Text>
        <Text style={s.note}>3.4 seconds · 24 kHz · Mono PCM16</Text>
      </Panel>
      <Action
        label="Transcribe audio"
        busy={job.busy}
        disabled={!dir}
        error={dir ? job.error : missing}
        run={() => job.run(() => transcribe(dir + '/announcement.wav'))}
      />
      {job.result && (
        <>
          <Panel title="Transcript">
            <Text selectable style={s.body}>
              {job.result.text || 'No speech detected.'}
            </Text>
          </Panel>
          <Panel title="Word timings">
            <View style={s.chips}>
              {job.result.segments.map(({ text, start, end }, i) => (
                <View key={i} style={styles.word}>
                  <Text style={s.link}>{text}</Text>
                  <Text style={styles.time}>
                    {start.toFixed(2)}–{end.toFixed(2)} s
                  </Text>
                </View>
              ))}
            </View>
          </Panel>
        </>
      )}
    </Demo>
  );
}
const styles = StyleSheet.create({
  word: {
    padding: 10,
    borderRadius: 8,
    backgroundColor: '#f4f3ff',
    flexGrow: 1,
  },
  time: {
    fontSize: 12,
    color: '#595b76',
    fontVariant: ['tabular-nums'],
    marginTop: 4,
  },
});

export function TicketDemo() {
  const dir = useContext(Samples);
  const [query, setQuery] = useState('Which platform?');
  const scan = useDemo<OcrResult>();
  const answer = useDemo<Answer>();
  const text = scan.result?.text ?? '';
  return (
    <Demo
      icon="ocr"
      model="Ask a ticket"
      detail="OCR and local search · 16 MB on first use"
    >
      {dir && (
        <SampleImage
          path={dir + '/ticket.png'}
          ratio={900 / 480}
          boxes={scan.result?.lines.map((l) => l.bounds) ?? []}
          description="Sample railway ticket"
        />
      )}
      <Action
        label="Read ticket"
        busy={scan.busy}
        error={dir ? scan.error : missing}
        disabled={!dir || answer.busy}
        run={() => {
          answer.reset();
          void scan.run(() => extractText(dir + '/ticket.png'));
        }}
      />
      {scan.result && (
        <>
          <Panel title="Text on the ticket">
            <Text selectable style={s.body}>
              {text || 'No text detected.'}
            </Text>
          </Panel>
          {!!text.trim() && (
            <>
              <Input
                label="Search the ticket"
                value={query}
                onChange={(v) => {
                  answer.reset();
                  setQuery(v);
                }}
                busy={answer.busy}
                choices={[
                  ['Platform', 'Which platform?'],
                  ['Departure', 'Departure time'],
                  ['Route', 'Brighton'],
                ]}
              />
              <Action
                label="Find a passage"
                busy={answer.busy}
                disabled={!query.trim()}
                error={answer.error}
                run={() =>
                  answer.run(async (signal) => {
                    const ticket = new Rag({ databasePath: ':memory:' });
                    await ticket.initialize();
                    try {
                      await ticket.index({
                        id: 'ticket.png',
                        text,
                      });
                      return await ticket.answer(query, { signal });
                    } finally {
                      await ticket.close();
                    }
                  })
                }
              />
              {answer.result && (
                <Panel title="Matching passage">
                  <Text selectable style={s.body}>
                    {answer.result.answer ??
                      'No match. Try a word printed on the ticket.'}
                  </Text>
                  {answer.result.sources.map((source, i) => (
                    <Text key={i} style={s.link}>
                      [{i + 1}] {source.id}
                    </Text>
                  ))}
                </Panel>
              )}
              <Text style={s.note}>
                The search index lives in memory for this question. No chat
                model or server is needed.
              </Text>
            </>
          )}
        </>
      )}
    </Demo>
  );
}
