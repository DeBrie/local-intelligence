const { copyFileSync } = require('node:fs');
const { join } = require('node:path');
const target = process.env.CARGO_TARGET_DIR || '../../rust/target';
copyFileSync('../../rust/sdk/PHONEME-NOTICES.txt', 'dist/PHONEME-NOTICES.txt');
copyFileSync(
  '../../rust/sdk/PDF-FONT-NOTICES.txt',
  'dist/PDF-FONT-NOTICES.txt',
);
copyFileSync(
  join(target, 'debug', 'local_intelligence_sdk.node'),
  `dist/sdks/typescript/local_intelligence_sdk.${process.platform}-${process.arch}.node`,
);
