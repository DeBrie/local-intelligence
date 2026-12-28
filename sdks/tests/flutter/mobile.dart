// Run this file as lib/main.dart in a clean Flutter consumer app.
import 'dart:io';
import 'package:flutter/widgets.dart';
import 'package:local_intelligence/local_intelligence.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  final base = Directory.systemTemp.path;
  final root = '$base/li-models';
  final result = File('$base/li-result.txt');
  String message;
  try {
    final report = await LocalIntelligence.execute({
      'op': 'model.compatibility',
      'modelId': 'mobilenet-v2-12',
    }) as Map;
    if (report['models'].single['compatible'] != true) {
      throw StateError('Missing ONNX runtime: $report');
    }
    final labels = await LocalIntelligence.execute({
      'op': 'vision.classify',
      'modelPath': root,
      'imagePath': '$root/dog.jpg',
      'limit': 1,
    }) as List;
    if (labels.single['label'] != 'Samoyed') {
      throw StateError('Unexpected classification $labels');
    }
    message = 'Samoyed';
    if (File('$root/model.gguf').existsSync()) {
      final reply = await LocalIntelligence.execute({
        'op': 'vision.chat',
        'modelPath': '$root/model.gguf',
        'projectorPath': '$root/mmproj.gguf',
        'imagePath': '$root/dog.jpg',
        'prompt': 'What animal is in this photo? Answer in a single word.',
        'maxTokens': 10,
      }) as String;
      if (!reply.toLowerCase().contains('dog')) {
        throw StateError('Unexpected visual answer $reply');
      }
      message = '$message ${reply.trim()}';
    }
    message = 'LI_PASS $message';
  } catch (e) {
    message = 'LI_FAILED $e';
  }
  result.writeAsStringSync(message, flush: true);
  runApp(Text(message, textDirection: TextDirection.ltr));
}
