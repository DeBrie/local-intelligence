import type {
  Acceleration,
  DatabasePath,
  ManagedModel,
  ModelInfoEntry,
  PiiProtection,
  Request,
  Responses,
} from './sdkTypes';

type Capabilities = Responses['model.compatibility'];
export type Run = <R extends Request>(
  request: R,
) => Promise<Responses[R['op']]>;
export type Transfer = (
  request: { op: 'model.download'; modelRoot: string; modelId: string },
  progress: (bytes: string) => boolean,
  signal?: AbortSignal,
) => Promise<ManagedModel>;

export interface LocalAIOptions {
  /** App-owned SDK model directory. Use an absolute path on mobile. */
  modelRoot: string;
  /** Required for indexing. May also specify an encrypted index. */
  databasePath?: DatabasePath;
  /** Defaults to true. Only setup, embed or chat with offline:false can fetch weights. */
  offline?: boolean;
  acceleration?: Acceleration;
  /** Exclude larger chat candidates from automatic selection. */
  maxDownloadBytes?: number;
}

export interface InstallOptions {
  signal?: AbortSignal;
  onProgress?: (event: {
    modelId: string;
    bytesDownloaded: number;
    totalBytes: number;
    stage: 'checking' | 'downloading' | 'ready';
  }) => void;
}

export interface ReviewOptions {
  pii?: boolean;
  protection?: PiiProtection;
  terms?: readonly string[];
  fields?: readonly string[];
  pdfOcr?: 'auto' | 'always';
}

function check(signal?: AbortSignal) {
  if (signal?.aborted) {
    const error = new Error('Model installation cancelled');
    error.name = 'AbortError';
    throw error;
  }
}

/** Shared typed facade over the same SDK operations on Node and mobile. */
export function createClient(
  run: Run,
  transfer: Transfer,
  options: LocalAIOptions,
  newId?: () => string,
) {
  const {
    modelRoot,
    databasePath,
    offline = true,
    acceleration = 'auto',
    maxDownloadBytes,
  } = options;
  if (!modelRoot?.trim()) throw new TypeError('Expected a model directory');
  if (
    maxDownloadBytes !== undefined &&
    (!Number.isSafeInteger(maxDownloadBytes) || maxDownloadBytes < 0)
  )
    throw new TypeError('Expected a nonnegative byte limit');

  /** Inspect native backends and model eligibility without downloading anything. */
  const capabilities = (): Promise<Capabilities> =>
    run({ op: 'model.compatibility', maxDownloadBytes });

  /** Verify existing packages or install missing ones. Retry to reuse completed packages. */
  async function setup(
    profile: string,
    { signal, onProgress }: InstallOptions = {},
  ) {
    check(signal);
    const plan = (await run({
      op: 'model.prepare',
      profile,
      mode: 'plan',
    })) as ModelInfoEntry[];
    const results: ManagedModel[] = [];
    for (const { id: modelId, sizeBytes: totalBytes } of plan) {
      const notify = (
        stage: 'checking' | 'downloading' | 'ready',
        bytesDownloaded: number,
      ) => {
        check(signal);
        onProgress?.({ stage, modelId, bytesDownloaded, totalBytes });
        check(signal);
      };
      notify('checking', 0);
      const target = { modelId, modelRoot };
      const status = await run({ op: 'model.status', ...target });
      check(signal);
      if (offline || status.state !== 'missing') {
        results.push(await run({ op: 'model.verify', ...target }));
      } else {
        if (maxDownloadBytes !== undefined && totalBytes > maxDownloadBytes)
          throw new Error(modelId + ' exceeds maxDownloadBytes');
        results.push(
          await transfer(
            { op: 'model.download', ...target },
            (bytes) => {
              notify('downloading', Number(bytes));
              return true;
            },
            signal,
          ),
        );
      }
      notify('ready', totalBytes);
    }
    return results;
  }

  /** Prefer an eligible installed chat model, then the device recommendation. */
  async function selectChat() {
    const report = await capabilities();
    const compact = report.models.find(
      (m) => m.compatible && m.operation === 'chat' && m.isDefault,
    );
    for (const modelId of new Set([report.recommendedChat, compact?.id])) {
      if (!modelId) continue;
      const status = await run({ op: 'model.status', modelId, modelRoot });
      if (status.state === 'ready') return modelId;
    }
    if (!report.recommendedChat)
      throw new Error(
        'No eligible chat model. Check capabilities(), the byte limit and ONNX Runtime.',
      );
    return report.recommendedChat;
  }

  /** Run portable text generation. The signal controls setup before inference. */
  async function chat(
    prompt: string,
    config: InstallOptions & { maxTokens?: number } = {},
  ) {
    if (!prompt.trim()) throw new TypeError('Expected a non-empty prompt');
    check(config.signal);
    const id = await selectChat();
    const [model] = await setup(id, config);
    check(config.signal);
    return run({
      op: 'chat',
      prompt,
      modelPath: model.path,
      acceleration,
      maxTokens: config.maxTokens,
    });
  }

  /** Embed a short passage with the catalog MiniLM model. */
  async function embed(text: string, config: InstallOptions = {}) {
    if (!text.trim()) throw new TypeError('Expected non-empty text');
    const [model] = await setup('embed', config);
    check(config.signal);
    return run({ op: 'embed', text, modelPath: model.path, acceleration });
  }

  function storage() {
    if (!databasePath)
      throw new Error('Set databasePath before indexing documents');
    return databasePath;
  }

  /** Return a handle scoped to one opaque document ID. */
  function indexed(id: string) {
    if (!id.trim()) throw new TypeError('Expected an opaque document ID');
    const database = { databasePath: storage() };
    return {
      id,
      /** Default to strict quotes. Non-strict mode returns matching passages. */
      async ask(question: string, { requireEvidence = true } = {}) {
        if (!question.trim()) throw new TypeError('Expected a question');
        const result = await run({
          op: 'rag.answer',
          ...database,
          question,
          documentIds: [id],
          answerMode: requireEvidence ? 'strict' : undefined,
        });
        return { ...result, citations: result.sources };
      },
      /** Remove this document from the index. */
      remove: () => run({ op: 'rag.remove', ...database, id }),
    };
  }

  function review(id: string, pages: readonly string[], redactions: number) {
    const count = pages.length;
    const snapshot = [...pages];
    let saved: ReturnType<typeof indexed> | undefined;
    return {
      pages: snapshot,
      redactions,
      /** Ask only after indexing the reviewed copy. */
      async ask(...args: Parameters<ReturnType<typeof indexed>['ask']>) {
        if (!saved) throw new Error('Review and index the document first');
        return saved.ask(...args);
      },
      /** Save the approved pages only, preserving page boundaries. */
      async index(approved: readonly string[] = snapshot) {
        const handle = indexed(id);
        if (approved.length !== count)
          throw new Error('Keep all pages in order, including blank pages');
        await run({
          op: 'document.ingest',
          databasePath: storage(),
          id,
          reviewedPages: [...approved],
        });
        saved = handle;
        return handle;
      },
    };
  }

  const documents = {
    /** Open lazily. Neither raw nor masked pages are persisted until index(). */
    async open(filePath: string, id = newId?.()) {
      if (!id?.trim())
        throw new TypeError('Supply an opaque document ID on mobile');
      const documentId = id;
      if (!filePath.trim())
        throw new TypeError('Expected a local document path');
      return {
        /** Mask personal information by default. Review returned pages before indexing. */
        async redact({
          pii = true,
          protection,
          terms,
          fields,
          pdfOcr,
        }: ReviewOptions = {}) {
          if (!pii && (protection || terms || fields))
            throw new TypeError('Masking options require pii');
          const source = {
            op: 'document.extract',
            filePath,
            modelRoot,
            acceleration,
            pdfOcr,
          } as const;
          const result = await run(
            pii
              ? {
                  ...source,
                  redactPII: true,
                  piiProtection: protection,
                  redactTerms: terms,
                  redactFields: fields,
                }
              : { ...source, redactPII: false },
          );
          return review(documentId, result.pages, result.redactions);
        },
      };
    },
    /** Start with already reviewed pages, including blank entries. */
    fromPages: (id: string, pages: readonly string[]) => review(id, pages, 0),
    indexed,
  };
  /** Release shared idle native sessions without deleting downloaded files. */
  const unload = () => run({ op: 'unload' });
  return { capabilities, setup, selectChat, chat, embed, documents, unload };
}

export type LocalAIClient = ReturnType<typeof createClient>;
