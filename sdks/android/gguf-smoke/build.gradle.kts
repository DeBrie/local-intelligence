plugins {
    id("com.android.library") version "8.8.0"
}

val repository = file("../build/gguf-release/consumer/dev/localintelligence/local-intelligence-gguf")
val sdkVersion = repository.listFiles()?.singleOrNull { it.isDirectory }?.name
    ?: error("Run python3 sdks/android/gguf.py first")

// Only this disposable consumer test APK includes the pinned GGUF fixture.
val testModel by tasks.registering(Sync::class) {
    from("../../../dist/benchmarks/smollm2-135m-instruct-q4_k_m.gguf")
    into(layout.buildDirectory.dir("testModel"))
    rename { "smoke.gguf" }
}

tasks.named("preBuild").configure { dependsOn(testModel) }

android {
    namespace = "dev.localintelligence.smoke"
    compileSdk = 35
    defaultConfig {
        minSdk = 24
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }
    sourceSets["androidTest"].assets.srcDir(testModel)
    // The Rust SDK uses ONNX's C API. The unused Java bridge in ORT 1.20
    // has 4 KiB ELF alignment, so leave it out of this 16 KiB-ready APK.
    packaging.jniLibs.excludes.add("**/libonnxruntime4j_jni.so")
    androidResources.noCompress.add("gguf")
}

dependencies {
    implementation("dev.localintelligence:local-intelligence-gguf:$sdkVersion")
    androidTestImplementation("androidx.test:runner:1.6.2")
}
