#!/usr/bin/env node
'use strict';
const fs = require('node:fs');
const { join, resolve, basename } = require('node:path');
const { parseArgs } = require('node:util');

function create() {
  const { positionals, values } = parseArgs({
    allowPositionals: true,
    options: {
      template: { type: 'string', short: 't', default: 'node' },
      packages: { type: 'string' },
      help: { type: 'boolean', short: 'h' },
    },
  });
  const usage =
    'create-local-intelligence-app <new-folder> [--template node|expo-chat|expo-documents] [--packages <tarball-directory>]';
  if (values.help) return console.log(usage);
  const template = values.template;
  if (
    positionals.length !== 1 ||
    !positionals[0].trim() ||
    values.packages?.trim() === '' ||
    !['node', 'expo-chat', 'expo-documents'].includes(template)
  )
    throw new Error(usage);
  const dest = resolve(positionals[0]);
  const name = basename(dest).toLowerCase();
  if (!/^[a-z][a-z0-9-]{0,62}$/.test(name))
    throw new Error(
      'Use a folder name starting with a letter, followed by letters, digits or hyphens.',
    );
  const mobile = template !== 'node';
  const packages = mobile
    ? ['core', ...(template === 'expo-chat' ? ['chat'] : [])]
    : ['sdk'];
  const dependencies = mobile
    ? {
        expo: '53.0.27',
        'expo-file-system': '~18.1.11',
        react: '19.0.0',
        'react-native': '0.79.6',
      }
    : {
        'onnxruntime-node':
          process.platform === 'darwin' && process.arch === 'x64'
            ? '1.22.0'
            : '1.31.1',
      };
  const archives = [];
  const local =
    values.packages ??
    (fs.existsSync(join(__dirname, '../../rust/sdk/Cargo.toml'))
      ? join(__dirname, '../../dist/starters')
      : null);
  let version;
  for (const key of packages) {
    const pkg = '@local-intelligence/' + key;
    if (local) {
      const prefix = 'local-intelligence-' + key + '-';
      const matches = fs.existsSync(local)
        ? fs
            .readdirSync(local)
            .filter(
              (file) =>
                file.startsWith(prefix) &&
                /^\d+\.\d+\.\d+\.tgz$/.test(file.slice(prefix.length)),
            )
        : [];
      if (matches.length !== 1)
        throw new Error(
          'Expected exactly one ' +
            pkg +
            ' tarball in ' +
            local +
            '. See the starter build instructions.',
        );
      const found = matches[0].slice(prefix.length, -4);
      if (version && version !== found)
        throw new Error('Use matching React Native package versions');
      version = found;
      archives.push(join(local, matches[0]));
      dependencies[pkg] = 'file:./vendor/' + matches[0];
    } else dependencies[pkg] = 'latest';
  }
  // Exclusive creation also rejects existing directories and symlinks.
  fs.mkdirSync(dest);
  if (archives.length) fs.mkdirSync(join(dest, 'vendor'));
  for (const file of archives)
    fs.copyFileSync(file, join(dest, 'vendor', basename(file)));
  const copy = (dir) =>
    fs.cpSync(join(__dirname, 'templates', dir), dest, { recursive: true });
  if (mobile) copy('expo');
  copy(template);
  const write = (file, data) =>
    fs.writeFileSync(join(dest, file), JSON.stringify(data, null, 2) + '\n');
  const scripts = mobile
    ? { start: 'expo start', android: 'expo run:android', ios: 'expo run:ios' }
    : {
        start: 'node index.cjs',
        chat: 'node index.cjs --chat',
        embed: 'node index.cjs --embed',
        models: 'local-intelligence setup',
      };
  write('package.json', {
    name,
    version: '0.0.1',
    private: true,
    main: mobile ? 'index.js' : 'index.cjs',
    scripts,
    dependencies,
    // Keep wildcard peers on the versions used by the native development build.
    overrides: mobile
      ? {
          expo: dependencies.expo,
          react: dependencies.react,
          'react-native': dependencies['react-native'],
          'react-dom': dependencies.react,
        }
      : undefined,
  });
  if (mobile) {
    const id = 'dev.localintelligence.app' + name.replaceAll('-', '');
    write('app.json', {
      expo: {
        name,
        slug: name,
        newArchEnabled: true,
        ios: { bundleIdentifier: id },
        android: { package: id },
      },
    });
  }
  fs.writeFileSync(
    join(dest, '.gitignore'),
    'node_modules/\n.expo/\nmodels/\n*.sqlite*\nvendor/\n',
  );
  console.log(
    'Created ' +
      name +
      '. Inside the new directory, run npm install, then ' +
      (mobile
        ? 'npm run android or npm run ios. Use a native build, not Expo Go.'
        : 'npm start. Run npm run embed for local inference.'),
  );
}
try {
  create();
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
