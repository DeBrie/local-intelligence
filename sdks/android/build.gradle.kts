import java.nio.file.Files
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.library")
    id("org.jetbrains.kotlin.android")
    `maven-publish`
    signing
}

// Keep opt-in publication outputs separate, including native slices, notices
// and Gradle intermediates. Rebuilding the portable SDK must never pick them up.
val ggufPackage = providers.gradleProperty("ggufPackage").orNull == "true"
if (ggufPackage) layout.buildDirectory.set(file("build/gguf-release"))
val generated = if (ggufPackage) layout.buildDirectory.dir("native").get().asFile else file("../dist")
val rust = file("../../rust")
// Optional operator-supplied native runtime. Only the instrumentation APK
// receives these files. The release artifact keeps the normal ORT dependency.
val qnnTestLibraries = providers.environmentVariable("LI_QNN_JNI_DIR").orNull?.let { path ->
    val root = File(path)
    val arm = root.resolve("arm64-v8a")
    require(path.isNotBlank() && root.isAbsolute && root.list()?.toList() == listOf("arm64-v8a") &&
        arm.isDirectory && !Files.isSymbolicLink(arm.toPath()) &&
        arm.listFiles()?.all { it.isFile && it.extension == "so" && !Files.isSymbolicLink(it.toPath()) } == true &&
        listOf("libonnxruntime.so", "libQnnHtp.so").all { arm.resolve(it).isFile }) {
        "LI_QNN_JNI_DIR must contain only arm64-v8a/ with libonnxruntime.so, libQnnHtp.so and any supporting .so files"
    }
    root
}
val prepareNotices by tasks.registering(Sync::class) {
    from(rust.resolve("sdk")) { include("PHONEME-NOTICES.txt", "PDF-FONT-NOTICES.txt") }
    if (ggufPackage) from("../gguf/NOTICES.txt") { rename { "GGUF-NOTICES.txt" } }
    into(layout.buildDirectory.dir("generated/sdkNotices"))
}
val prepareSdk by tasks.registering(Exec::class) {
    inputs.property("gguf", providers.environmentVariable("LI_MOBILE_GGUF").orElse("0"))
    inputs.property("vlm", providers.environmentVariable("LI_MOBILE_VLM").orElse("0"))
    inputs.files(fileTree(rust) {
        include("Cargo.*", "mobile/build.sh", "mobile/vulkan.sh", "runtime/src/*.c", "sdk/src/*.json")
        for (crate in listOf("sdk", "runtime", "retrieval", "tokenizer")) {
            include("$crate/Cargo.toml", "$crate/build.rs", "$crate/src/**/*.rs")
        }
    })
    outputs.dir(generated.resolve("host/uniffi"))
    outputs.dir(generated.resolve("android"))
    commandLine("bash", rust.resolve("mobile/build.sh"), "android", "sdk")
    if (ggufPackage) {
        environment("LI_MOBILE_GGUF", "vulkan")
        environment("LI_MOBILE_VLM", "0")
        args(generated.absolutePath)
    }
}
tasks.named("preBuild").configure { dependsOn(prepareSdk, prepareNotices) }

android {
    namespace = "com.localintelligence"
    compileSdk = 35
    defaultConfig {
        minSdk = 24
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        consumerProguardFiles("consumer-rules.pro")
    }
    sourceSets["main"].apply {
        assets.srcDir(prepareNotices)
        java.srcDir(generated.resolve("host/uniffi"))
        jniLibs.srcDir(generated.resolve("android"))
    }
    if (qnnTestLibraries != null) {
        sourceSets["androidTest"].jniLibs.srcDir(qnnTestLibraries)
        packaging.jniLibs.keepDebugSymbols.add("**/libQnn*.so")
    }
    publishing {
        singleVariant("release") {
            if (!ggufPackage) {
                withSourcesJar()
                withJavadocJar()
            }
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}
kotlin { compilerOptions { jvmTarget.set(JvmTarget.JVM_17) } }

dependencies {
    androidTestImplementation("androidx.test:runner:1.6.2")
    implementation("net.java.dev.jna:jna:5.17.0@aar")
    val onnxRuntime = "com.microsoft.onnxruntime:onnxruntime-android:1.20.0"
    if (qnnTestLibraries == null) implementation(onnxRuntime) else releaseImplementation(onnxRuntime)
}

val sdkPublication = publishing.publications.register<MavenPublication>("sdk") {
    groupId = "dev.localintelligence"
    artifactId = if (ggufPackage) "local-intelligence-gguf" else "local-intelligence"
    version = "0.2.1"
    afterEvaluate { from(components["release"]) }
    pom {
        name.set(if (ggufPackage) "Local Intelligence GGUF" else "Local Intelligence")
        description.set("On-device inference, tokenization and retrieval for Android")
        url.set("https://localintelligence.dev")
        licenses {
            license {
                name.set("MIT")
                url.set("https://opensource.org/license/mit")
            }
        }
        developers {
            developer {
                id.set("DeBrie")
                name.set("Local Intelligence")
                url.set("https://github.com/DeBrie")
            }
        }
        scm {
            url.set("https://github.com/DeBrie/local-intelligence")
            connection.set("scm:git:https://github.com/DeBrie/local-intelligence.git")
            developerConnection.set("scm:git:ssh://git@github.com/DeBrie/local-intelligence.git")
        }
    }
}
publishing.repositories.maven {
    name = "staging"
    url = layout.buildDirectory.dir("staging").get().asFile.toURI()
}
if (!ggufPackage) providers.environmentVariable("MAVEN_SIGNING_KEY").orNull?.let { key ->
    signing {
        useInMemoryPgpKeys(key, providers.environmentVariable("MAVEN_SIGNING_PASSWORD").orNull)
        sign(sdkPublication.get())
    }
}
