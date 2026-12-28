import 'package:local_intelligence/local_intelligence.dart';

Future<void> main(List<String> args) async {
  final device = await LocalIntelligence.execute({'op': 'device'},
      libraryPath: args.firstOrNull);
  print(device);
}
