import React, { useEffect, useRef, useState } from 'react';
import {
  ActivityIndicator,
  Keyboard,
  KeyboardAvoidingView,
  Platform,
  Pressable,
  ScrollView,
  StyleSheet,
  Text,
  TextInput,
  View,
} from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { useHeaderHeight } from '@react-navigation/elements';
import Svg, { Path } from 'react-native-svg';

export const ModelRoot = React.createContext<string | undefined>(undefined);
export const Samples = React.createContext<string | undefined>(undefined);

const icons = {
  core: 'M6 6h12v12H6z M10 10h4v4h-4z M9 2v4 M15 2v4 M9 18v4 M15 18v4 M2 9h4 M2 15h4 M18 9h4 M18 15h4',
  pii: 'M12 2L3 6v5q0 7 9 11 9-4 9-11V6z M8 12l3 3 5-6',
  sentiment:
    'M2 12a10 10 0 1 0 20 0a10 10 0 1 0 -20 0 M8 9v1 M16 9v1 M8 15q4 4 8 0',
  search: 'M3 10a7 7 0 1 0 14 0a7 7 0 1 0 -14 0 M15 15l6 6',
  chat: 'M4 4h16v13H9l-5 4z M8 9h8 M8 13h5',
  translation:
    'M2 5h12 M8 2v3 M12 5Q10 13 3 16 M5 9l6 6 M12 21l5-12 5 12 M14 17h6',
  speech: 'M3 9h4l5-5v16l-5-5H3z M16 9q3 3 0 6 M19 5q7 7 0 14',
  ocr: 'M3 8V3h5 M16 3h5v5 M21 16v5h-5 M8 21H3v-5 M7 9h10 M7 12h10 M7 15h6',
  vision: 'M2 12Q12 -3 22 12Q12 27 2 12 M9 12a3 3 0 1 0 6 0a3 3 0 1 0 -6 0',
  transcription: 'M3 10v4 M7 6v12 M11 2v20 M15 7v10 M19 5v14 M23 10v4',
  rag: 'M12 6Q8 3 2 4v15q6-1 10 2 4-3 10-2V4q-6-1-10 2v15',
  vectors: 'M3 6l9-4 9 4-9 4z M3 12l9 4 9-4 M3 18l9 4 9-4',
};
export type Icon = keyof typeof icons;
export function SymbolIcon({ name }: { name: Icon }) {
  return (
    <View style={s.icon}>
      <Svg width={25} height={25} viewBox="0 0 24 24">
        <Path
          d={icons[name]}
          stroke="#453cc1"
          strokeWidth={1.8}
          strokeLinecap="round"
          strokeLinejoin="round"
          fill="none"
        />
      </Svg>
    </View>
  );
}

export function Demo({
  icon,
  model,
  detail,
  children,
}: React.PropsWithChildren<{ icon: Icon; model: string; detail: string }>) {
  const { bottom } = useSafeAreaInsets();
  const header = useHeaderHeight();
  return (
    <KeyboardAvoidingView
      style={s.screen}
      behavior={Platform.OS === 'ios' ? 'padding' : undefined}
      keyboardVerticalOffset={header}
    >
      <ScrollView
        keyboardShouldPersistTaps="handled"
        contentContainerStyle={[s.content, { paddingBottom: bottom + 24 }]}
      >
        <View style={s.row}>
          <SymbolIcon name={icon} />
          <View style={s.grow}>
            <Text style={s.title}>{model}</Text>
            <Text style={s.note}>{detail}</Text>
          </View>
        </View>
        {children}
      </ScrollView>
    </KeyboardAvoidingView>
  );
}

export function Panel({
  title,
  children,
}: React.PropsWithChildren<{ title: string }>) {
  return (
    <View style={s.card}>
      <Text style={s.label}>{title}</Text>
      {children}
    </View>
  );
}

export function Input({
  label,
  value,
  onChange,
  busy,
  choices = [],
  maxLength = 1000,
}: {
  label: string;
  value: string;
  onChange: (text: string) => void;
  busy: boolean;
  choices?: [string, string][];
  maxLength?: number | null;
}) {
  return (
    <Panel title={label}>
      <TextInput
        accessibilityLabel={label}
        multiline
        editable={!busy}
        value={value}
        onChangeText={onChange}
        style={s.field}
        maxLength={maxLength ?? undefined}
      />
      {choices.length > 0 && (
        <View style={s.chips}>
          {choices.map(([name, text]) => (
            <Pressable
              key={name}
              accessibilityRole="button"
              disabled={busy}
              onPress={() => onChange(text)}
              style={({ pressed }) => [s.chip, pressed && s.dim]}
            >
              <Text style={s.link}>{name}</Text>
            </Pressable>
          ))}
        </View>
      )}
    </Panel>
  );
}

// Only the active run can publish results. Leaving a screen also interrupts
// generation or playback and ignores late completions from non-cancellable APIs.
export function useDemo<T>() {
  const active = useRef<AbortController | null>(null);
  const [stopped, setStopped] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [result, setResult] = useState<T>();
  useEffect(
    () => () => {
      active.current?.abort();
      active.current = null;
    },
    [],
  );
  function reset() {
    setStopped(false);
    setError('');
    setResult(undefined);
  }
  async function run(
    work: (signal: AbortSignal, emit: (value: T) => void) => Promise<T>,
  ) {
    if (active.current) return;
    const controller = new AbortController();
    active.current = controller;
    Keyboard.dismiss();
    reset();
    setBusy(true);
    const emit = (value: T) => {
      if (!controller.signal.aborted) setResult(value);
    };
    try {
      emit(await work(controller.signal, emit));
    } catch (e) {
      if (!controller.signal.aborted)
        setError(e instanceof Error ? e.message : String(e));
    } finally {
      if (active.current === controller) {
        active.current = null;
        setBusy(false);
      }
    }
  }
  return {
    busy,
    error,
    result,
    run,
    reset,
    stopped,
    stop: () => {
      setStopped(true);
      active.current?.abort();
    },
  };
}

export function Action({
  label,
  run,
  busy,
  error,
  stop,
  disabled = false,
}: {
  label: string;
  run: () => void;
  busy: boolean;
  error: string;
  stop?: () => void;
  disabled?: boolean;
}) {
  const locked = busy ? !stop : disabled;
  return (
    <View style={s.action}>
      <Pressable
        accessibilityRole="button"
        disabled={locked}
        onPress={busy ? stop : run}
        style={({ pressed }) => [
          s.button,
          busy && stop && s.stop,
          (locked || pressed) && s.dim,
        ]}
      >
        {busy && <ActivityIndicator color="white" />}
        <Text style={s.buttonText}>
          {busy ? (stop ? 'Stop' : 'Running…') : label}
        </Text>
      </Pressable>
      {!!error && (
        <Text accessibilityRole="alert" style={s.error}>
          {error}
        </Text>
      )}
    </View>
  );
}

export const s = StyleSheet.create({
  screen: { flex: 1, backgroundColor: '#f4f5fa' },
  content: {
    padding: 20,
    gap: 18,
    width: '100%',
    maxWidth: 650,
    alignSelf: 'center',
  },
  icon: {
    width: 46,
    height: 46,
    backgroundColor: '#e6e5ff',
    alignItems: 'center',
    justifyContent: 'center',
    borderRadius: 14,
  },
  row: { flexDirection: 'row', alignItems: 'center', gap: 12 },
  grow: { flex: 1 },
  title: { fontSize: 19, fontWeight: '700', color: '#19192e', marginBottom: 3 },
  note: { fontSize: 14, lineHeight: 20, color: '#61647b' },
  label: { fontSize: 15, fontWeight: '700', color: '#3e4159' },
  card: {
    padding: 16,
    borderRadius: 16,
    backgroundColor: '#fff',
    gap: 12,
    borderWidth: 1,
    borderColor: '#e1e3ee',
  },
  field: {
    backgroundColor: '#f5f6fb',
    borderRadius: 10,
    padding: 12,
    minHeight: 78,
    textAlignVertical: 'top',
    fontSize: 17,
    lineHeight: 24,
    color: '#19192e',
  },
  chips: { flexDirection: 'row', gap: 8, flexWrap: 'wrap' },
  chip: {
    backgroundColor: '#eeedff',
    paddingVertical: 10,
    paddingHorizontal: 13,
    borderRadius: 18,
  },
  link: { fontSize: 14, fontWeight: '600', color: '#4940bd' },
  button: {
    backgroundColor: '#5146cf',
    minHeight: 50,
    borderRadius: 13,
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'center',
    gap: 10,
  },
  buttonText: { fontSize: 16, fontWeight: '700', color: 'white' },
  action: { gap: 10 },
  dim: { opacity: 0.6 },
  stop: { backgroundColor: '#b13545' },
  error: { fontSize: 15, color: '#a52b39', lineHeight: 22 },
  body: { fontSize: 17, lineHeight: 25, color: '#20223b' },
  answer: { fontSize: 22, fontWeight: '600', lineHeight: 30, color: '#26235d' },
  line: { borderTopColor: '#e9e9f2', borderTopWidth: 1, paddingTop: 10 },
  score: {
    color: '#17725b',
    fontSize: 15,
    fontWeight: '700',
    fontVariant: ['tabular-nums'],
  },
});
