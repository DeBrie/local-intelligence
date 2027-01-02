# Android GGUF package

Use the standalone SDK on Android API 24 or later. GGUF runs on `arm64-v8a` and `x86_64` with CPU and optional Vulkan. The `x86` and `armeabi-v7a` slices retain portable operations only. The package contains no model weights.

## Install from a trusted CI run

Download the `android-gguf` artifact from [Verify mobile GGUF packages](../../.github/workflows/mobile-gguf.yml) and extract it in the Android project root. Verify and unpack the inner archive, substituting the version you downloaded.

```bash
shasum -a 256 -c local-intelligence-gguf-0.2.1.zip.sha256
unzip local-intelligence-gguf-0.2.1.zip -d vendor/gguf
```

Add the local repository in `settings.gradle.kts`. Keep Google and Maven Central enabled for Android, Kotlin, JNA and ONNX Runtime dependencies.

```kotlin
dependencyResolutionManagement {
    repositories {
        exclusiveContent {
            forRepository { maven { url = uri("vendor/gguf") } }
            filter { includeModule("dev.localintelligence", "local-intelligence-gguf") }
        }
        google()
        mavenCentral()
    }
}
```

Replace the standard `dev.localintelligence:local-intelligence` dependency in the app's `build.gradle.kts`. Both packages contain the same classes and JNI library.

```kotlin
dependencies {
    implementation("dev.localintelligence:local-intelligence-gguf:0.2.1")
}
```

The SDK uses the ONNX Runtime C API. If no other component uses the ONNX Runtime Java API, exclude its unused 4 KiB-aligned Java bridge as shown below. Otherwise, choose an ONNX Runtime version compatible with your app and verify its native libraries. Check the final APK for 16 KiB page support, including all transitive libraries.

```kotlin
android {
    packaging.jniLibs.excludes.add("**/libonnxruntime4j_jni.so")
}
```

## Load a model

[Install a verified GGUF file](../MODELS.md#use-a-managed-gguf-file) separately. Pass its absolute path on a worker thread. Use `cpu` for CPU-only inference or `auto` to try Vulkan and allow CPU fallback. A strict `vulkan` request fails if it cannot offload.

```kotlin
import com.localintelligence.LocalIntelligence
import org.json.JSONObject

fun generate(path: String, onToken: (String) -> Boolean) {
    check(LocalIntelligence.device().getBoolean("gguf"))
    val request = JSONObject().put("modelPath", path).put("ggufAcceleration", "auto")
    try {
        val placement = LocalIntelligence.execute(request.put("op", "gguf.probe")) as JSONObject
        println(placement.getString("provider"))
        request.put("op", "chat").put("prompt", "Describe a sunrise.").put("maxTokens", 32)
        LocalIntelligence.stream(request.toString()) { token -> onToken(token) }
    } finally {
        LocalIntelligence.execute(JSONObject().put("op", "unload"))
    }
}
```

Returning false cancels generation and raises an SDK exception. The example unloads after a single request. For repeated usage, wait for all in-flight operations before unloading.

## Build and test locally

Use Python 3.11+, JDK 17, Rust, CMake, Clang and an Android SDK with `ANDROID_HOME` set. From the repository root, run the following with one API 35 x86_64 emulator connected. The build downloads and checks the pinned Vulkan and SPIR-V headers.

```bash
rustup target add aarch64-linux-android x86_64-linux-android armv7-linux-androideabi i686-linux-android
sdkmanager 'ndk;27.1.12297006' 'platforms;android-35' 'cmake;3.22.1'
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/27.1.12297006"
export PATH="$ANDROID_HOME/cmake/3.22.1/bin:$PATH"
python3 -m unittest discover -s sdks/android -p test_gguf.py
python3 sdks/gguf/fixture.py
python3 sdks/android/gguf.py
apps/playground/android/gradlew -p sdks/android/gguf-smoke connectedDebugAndroidTest
```

The build writes the Maven ZIP and SHA-256 file under `sdks/android/build/gguf/`. Only the separate instrumentation APK receives the test weights. It resolves the SDK from the unpacked ZIP and checks CPU generation, cancellation, unloading and reloading. Test Vulkan placement separately on [physical hardware](../tests/README.md#sustained-android-inference).
