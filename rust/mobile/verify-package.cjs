// npm runs this before packing or publishing core. Refuse incomplete native releases.
const fs = require('node:fs');
const path = require('node:path');
const name = 'local_intelligence_mobile';
const framework = 'ios/LocalIntelligence.xcframework';
const required = [
  `host/${name}.swift`,
  `host/uniffi/${name}/${name}.kt`,
  ...['arm64-v8a', 'armeabi-v7a', 'x86_64', 'x86'].map(
    (abi) => `android/${abi}/lib${name}.so`,
  ),
  `${framework}/Info.plist`,
  ...['ios-arm64', 'ios-arm64_x86_64-simulator'].flatMap((arch) =>
    [`lib${name}.a`, `Headers/${name}FFI.h`, 'Headers/module.modulemap'].map(
      (file) => `${framework}/${arch}/${file}`,
    ),
  ),
];
const root = path.resolve(__dirname, '../../libs/core/dist/mobile');
for (const file of required) {
  const stat = fs.statSync(path.join(root, file), { throwIfNoEntry: false });
  if (!stat?.isFile() || !stat.size) {
    throw new Error(
      `Missing ${file}. Run rust/mobile/build.sh all before packing core.`,
    );
  }
}

// Ship a readable copy alongside the notices embedded in the native library.
for (const notice of ['PHONEME-NOTICES.txt', 'PDF-FONT-NOTICES.txt']) {
  fs.copyFileSync(
    path.resolve(__dirname, '../sdk', notice),
    path.join(root, notice),
  );
}
