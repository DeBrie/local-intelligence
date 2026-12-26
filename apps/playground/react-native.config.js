// Local native libraries are linked explicitly. The demos use core's portable
// engines, so the optional platform adapters (ML Kit, MediaPipe, etc.) stay out.
module.exports = {
  dependencies: Object.fromEntries(
    Object.keys(require('./package.json').dependencies)
      .filter((name) => name.startsWith('@local-intelligence/'))
      .map((name) => [name, { platforms: { android: null, ios: null } }]),
  ),
};
