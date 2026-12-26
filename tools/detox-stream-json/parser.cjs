// Detox 20 expects the v1 JSONL parser factory to return a Node stream.
const { parser } = require('stream-json-patched/jsonl/parser.js');

exports.make = parser.asStream;
