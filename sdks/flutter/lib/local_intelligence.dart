import 'dart:convert';
import 'dart:ffi';
import 'dart:io';
import 'dart:isolate';

import 'package:ffi/ffi.dart';

typedef _Listener = Int Function(Pointer<Uint8>, Size, Pointer<Void>);
typedef _Execute = Int Function(Pointer<Utf8>,
    Pointer<NativeFunction<_Listener>>, Pointer<Void>, Pointer<Pointer<Utf8>>);
typedef _Call = int Function(Pointer<Utf8>, Pointer<NativeFunction<_Listener>>,
    Pointer<Void>, Pointer<Pointer<Utf8>>);

/// A native SDK failure. Error messages may contain local paths.
class LocalIntelligenceException implements Exception {
  final String message;
  const LocalIntelligenceException(this.message);
  @override
  String toString() => message;
}

/// Opens the Local Intelligence C ABI from a trusted native library.
class LocalIntelligence {
  final _Call _execute;
  final void Function(Pointer<Utf8>) _free;
  LocalIntelligence._(DynamicLibrary lib)
      : _execute = lib.lookupFunction<_Execute, _Call>('li_execute'),
        _free = lib.lookupFunction<Void Function(Pointer<Utf8>),
            void Function(Pointer<Utf8>)>('li_free');

  factory LocalIntelligence.open({String? libraryPath}) {
    if (libraryPath != null) {
      return LocalIntelligence._(DynamicLibrary.open(libraryPath));
    }
    if (Platform.isIOS) return LocalIntelligence._(DynamicLibrary.process());
    return LocalIntelligence._(DynamicLibrary.open(Platform.isWindows
        ? 'local_intelligence_sdk.dll'
        : Platform.isMacOS
            ? 'liblocal_intelligence_sdk.dylib'
            : 'liblocal_intelligence_sdk.so'));
  }

  /// Run away from the calling isolate. Suitable for Flutter UI event handlers.
  static Future<Object?> execute(Map<String, Object?> request,
      {String? libraryPath}) {
    return Isolate.run(() =>
        LocalIntelligence.open(libraryPath: libraryPath).executeSync(request));
  }

  /// Run in a worker isolate for inference. Return false from onDelta to cancel.
  /// Only use an onDelta callback with a build containing a chat backend.
  Object? executeSync(Map<String, Object?> request,
      {bool Function(String delta)? onDelta}) {
    final input = jsonEncode(request).toNativeUtf8();
    final output = calloc<Pointer<Utf8>>();
    NativeCallable<_Listener>? listener;
    Object? callbackError;
    StackTrace? callbackStack;
    try {
      if (onDelta != null) {
        listener = NativeCallable<_Listener>.isolateLocal(
            (Pointer<Uint8> data, int length, Pointer<Void> _) {
          try {
            return onDelta(utf8.decode(data.asTypedList(length))) ? 1 : 0;
          } catch (error, stack) {
            callbackError = error;
            callbackStack = stack;
            return 0;
          }
        }, exceptionalReturn: 0);
      }
      final code =
          _execute(input, listener?.nativeFunction ?? nullptr, nullptr, output);
      if (callbackError != null) {
        Error.throwWithStackTrace(callbackError!, callbackStack!);
      }
      if (output.value == nullptr) {
        throw const LocalIntelligenceException('Missing native result');
      }
      final text = output.value.toDartString();
      if (code != 0) throw LocalIntelligenceException(text);
      return jsonDecode(text);
    } finally {
      listener?.close();
      _free(output.value);
      calloc.free(output);
      malloc.free(input);
    }
  }
}
