import 'dart:io';
import 'package:local_intelligence/local_intelligence.dart';

void check(bool value) {
  if (!value) throw StateError('Unexpected SDK response');
}

Future<void> main(List<String> args) async {
  final path = args.single;
  final sdk = LocalIntelligence.open(libraryPath: path);
  final device =
      await LocalIntelligence.execute({'op': 'device'}, libraryPath: path);
  check(device is Map && device['cpuThreads'] > 0);
  try {
    sdk.executeSync({'op': 'unknown'});
    throw StateError('Invalid request succeeded');
  } on LocalIntelligenceException catch (error) {
    check(error.message.contains('Unknown operation'));
  }
  final root = Directory.systemTemp.createTempSync('li-dart-');
  try {
    final base = {'databasePath': '${root.path}/notes.db', 'table': 'notes'};
    sdk.executeSync({
      ...base,
      'op': 'rag.index',
      'id': 'a',
      'text': 'The deposit is £450.'
    });
    final request = {
      ...base,
      'op': 'rag.answer',
      'answerMode': 'strict',
      'question': 'What is the deposit?'
    };
    var stream = '';
    final result = sdk.executeSync(request, onDelta: (delta) {
      stream += delta;
      return true;
    }) as Map;
    check(stream.contains('£450') && result['answer'] == stream);
    try {
      sdk.executeSync(request, onDelta: (_) => false);
      throw StateError('Cancellation ignored');
    } on LocalIntelligenceException catch (error) {
      check(error.message.contains('cancelled'));
    }
  } finally {
    root.deleteSync(recursive: true);
  }
}
