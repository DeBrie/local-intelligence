const fs = require('node:fs');
const { imageSize } = require('image-size-patched');

// Metro 0.82 calls the v1 synchronous API with either a buffer or a filename.
// Keep the original 512 KiB header limit when using the v2 buffer API.
module.exports = function getImageSize(input) {
  if (typeof input !== 'string') return imageSize(input);

  const fd = fs.openSync(input, 'r');
  try {
    const header = Buffer.alloc(Math.min(fs.fstatSync(fd).size, 512 * 1024));
    const length = fs.readSync(fd, header);
    return imageSize(header.subarray(0, length));
  } finally {
    fs.closeSync(fd);
  }
};
