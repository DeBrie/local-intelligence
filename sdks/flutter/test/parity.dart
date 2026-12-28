import 'dart:convert';
import 'dart:io';
import 'package:local_intelligence/local_intelligence.dart';

Future<void> main(List<String> args) async {
  final sdk = LocalIntelligence.open(libraryPath: args.single);
  await for (final line
      in stdin.transform(utf8.decoder).transform(const LineSplitter())) {
    final request = jsonDecode(line) as Map<String, Object?>;
    final streaming =
        const {'chat', 'chat.completion', 'transcribe'}.contains(request['op']);
    final deltas = StringBuffer();
    final value = sdk.executeSync(request,
        onDelta: streaming
            ? (part) {
                deltas.write(part);
                return true;
              }
            : null);
    if (streaming) {
      final expected = value is String ? value : (value as Map)['text'];
      if (deltas.isEmpty || deltas.toString() != expected) {
        throw StateError('Stream did not reconstruct the response');
      }
      try {
        sdk.executeSync(request, onDelta: (_) => false);
        throw StateError('Cancellation ignored');
      } on LocalIntelligenceException catch (error) {
        if (!error.message.toLowerCase().contains('cancelled')) rethrow;
      }
    }
    stdout.writeln(jsonEncode(value));
  }
}
