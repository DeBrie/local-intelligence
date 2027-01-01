# Create a Local Intelligence app

Generate a Node app or an Expo app for Android and iOS. The generator writes a new directory and leaves installation to your package manager.

These APIs and templates require a build from this branch. The current public SDK and React Native releases predate them. Do not mix the local archives with older registry packages.

## First inference in a Node app

Use Node 22.13+ and a matching host archive from [Build the archives](#build-the-archives). From the repository root, run

```sh
npx --yes --package=./tools/create-local-intelligence-app create-local-intelligence-app my-app --packages ./dist/starters
cd my-app
npm install
npm start
npm run embed
```

The first command in the app after installation indexes two sample pages and prints a £450 quote from page 2 without a network request. The embedding example downloads and verifies MiniLM (23 MB) and prints the vector length, 384. The app supplies the ONNX Runtime library from its dependencies. The five-minute target assumes a prebuilt SDK and a working network. Native compilation and hardware setup can take longer.

- Run `npm run chat` for text generation. This starter limits each new model to 200 MB, so it selects the smaller chat model (139 MB).
- Run `npm run models` for an interactive picker with sizes and a confirmation prompt. Press Ctrl+C to stop the transfer. Repeating setup verifies completed packages and restarts the interrupted package. A slow network read can delay cancellation.
- Run `npm run models -- chat --offline` to verify the compact chat model. Keep the models directory in place and disconnect to repeat inference offline.
- For scripts, use `npx local-intelligence setup documents --dry-run` or `npx local-intelligence setup chat-auto`. Progress goes to stderr and JSON goes to stdout.

## Expo starters

Use the [mobile archives](#build-the-archives) and an Android or iOS development environment. The templates use Expo SDK 53 with React Native 0.79 and the New Architecture. Expo Go lacks the native modules.

```sh
node tools/create-local-intelligence-app/index.cjs my-chat --template expo-chat
node tools/create-local-intelligence-app/index.cjs my-docs --template expo-documents
cd my-chat
npm install
npm run android
```

For iOS, use `npm run ios` on macOS. Run the same installation and build steps in `my-docs`. Rebuild after changing native dependencies. The generator copies local archives into the app's ignored `vendor/` folder. Preserve those files for reinstalls.

- **Chat** lets you prepare or cancel a verified model download and stream or stop an answer. After installation, try a prompt in airplane mode.
- **Documents** lets you edit a sample contract, approve its pages for indexing, ask about the renewal fee and try an unsupported question. The sample uses a local SQLite file and stores the text as approved. Use synthetic data.

## Build the archives

Contributors need stable Rust, Node 22.13+ and the repository dependencies. Use a fresh archive directory with one version per package. Pass `--packages /absolute/archive/directory` to use another directory.

```sh
npm ci
mkdir -p dist/starters
npm pack ./sdks/typescript --pack-destination dist/starters
```

The Node prepack script builds for the current host. For Expo, use macOS with the [mobile prerequisites](../../rust/mobile/README.md#building-from-source) for both platforms. From the repository root run

```sh
rust/mobile/build.sh all
npm run build -w @local-intelligence/core
npm run build -w @local-intelligence/chat
npm pack ./libs/core ./libs/chat --pack-destination dist/starters
```

The checkout generator uses `dist/starters` by default. After coordinated publication, the standalone command will be `npx create-local-intelligence-app my-app` with the same template flags. Test the generator itself with `node --test tools/create-local-intelligence-app/starter.test.cjs`.
