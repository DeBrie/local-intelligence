import 'dart:io';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:local_intelligence/local_intelligence.dart';

void main() {
  testWidgets('review an offline answer in the Flutter engine', (tester) async {
    final path = Platform.environment['LI_LIBRARY_PATH'];
    expect(path, isNotEmpty, reason: 'Set LI_LIBRARY_PATH to the host SDK');
    final root = Directory.systemTemp.createTempSync('li-flutter-');
    addTearDown(() => root.deleteSync(recursive: true));
    final location = {'databasePath': '${root.path}/review.sqlite'};

    // Native IO uses worker isolates and real time, outside the fake widget clock.
    final answer = await tester.runAsync(() async {
      await LocalIntelligence.execute({
        ...location,
        'op': 'rag.index',
        'id': 'terms',
        'text': 'The deposit is £450.',
      }, libraryPath: path);
      Future<Map> ask(String question) async =>
          await LocalIntelligence.execute({
            ...location,
            'op': 'rag.answer',
            'answerMode': 'strict',
            'question': question,
          }, libraryPath: path) as Map;
      final missing = await ask('When is the deposit due?');
      expect(missing['status'], 'no_match');
      expect(missing['answer'], isNull);
      final result = await ask('What is the deposit?');
      expect(result['sources'].single['id'], 'terms');
      return result['answer'] as String;
    });
    expect(answer, isNotNull);
    await tester.pumpWidget(Text(answer!, textDirection: TextDirection.ltr));
    expect(find.text('[1] The deposit is £450.'), findsOneWidget);
  });
}
