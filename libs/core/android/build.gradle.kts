import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.library")
    id("org.jetbrains.kotlin.android")
}

val mobileDir = file("../dist/mobile")
val bindings = mobileDir.resolve("host/uniffi")
val nativeLibs = mobileDir.resolve("android")
val mobileOutputs = listOf("arm64-v8a", "armeabi-v7a", "x86", "x86_64").map {
    nativeLibs.resolve("$it/liblocal_intelligence_mobile.so")
} + bindings.resolve("local_intelligence_mobile/local_intelligence_mobile.kt")

// npm releases ship bindings and native libraries. Only source checkouts need Rust.
val rust = file("../../../rust")
val mobileBuild = rust.resolve("mobile/build.sh")
if (mobileBuild.isFile) {
    val prepareMobile by tasks.registering(Exec::class) {
        inputs.property("gguf", providers.environmentVariable("LI_MOBILE_GGUF").orElse("0"))
        inputs.property("vlm", providers.environmentVariable("LI_MOBILE_VLM").orElse("0"))
        inputs.files(fileTree(rust) {
            include("Cargo.toml", "Cargo.lock", "mobile/build.sh", "mobile/vulkan.sh", "runtime/src/*.c", "sdk/src/*.json")
            for (crate in listOf("mobile", "sdk", "runtime", "retrieval", "tokenizer")) {
                include("$crate/Cargo.toml", "$crate/build.rs", "$crate/src/**/*.rs")
            }
        })
        outputs.files(mobileOutputs)
        workingDir = rust
        commandLine("bash", mobileBuild.absolutePath, "android")
    }
    tasks.named("preBuild").configure { dependsOn(prepareMobile) }
} else {
    check(mobileOutputs.all { it.isFile }) { "Incomplete @local-intelligence/core Android distribution" }
}

android {
    namespace = "com.localintelligence.core"
    compileSdk = 34

    defaultConfig {
        minSdk = 24
        targetSdk = 34
        consumerProguardFiles("consumer-rules.pro")
    }

    buildTypes {
        release {
            isMinifyEnabled = false
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    sourceSets {
        getByName("main") {
            java.srcDir(bindings)
            jniLibs.srcDir(nativeLibs)
        }
    }
}

kotlin {
    compilerOptions {
        jvmTarget.set(JvmTarget.JVM_17)
    }
}

dependencies {
    implementation("com.microsoft.onnxruntime:onnxruntime-android:1.20.0")
    implementation("net.java.dev.jna:jna:5.17.0@aar")
    implementation("com.facebook.react:react-android")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.7.3")
}
