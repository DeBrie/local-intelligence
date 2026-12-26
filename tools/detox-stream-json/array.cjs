// Bunyamin still imports the v1 StreamArray path.
const {
  streamArray,
} = require('stream-json-patched/streamers/stream-array.js');

exports.withParser = streamArray.withParserAsStream;
