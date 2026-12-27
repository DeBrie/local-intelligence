import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.library")
    id("org.jetbrains.kotlin.android")
    `maven-publish`
    signing
}

val generated = file("../dist")
val rust = file("../../rust")
val prepareNotices by tasks.registering(Sync::class) {
    from(rust.resolve("sdk")) { include("PHONEME-NOTICES.txt", "PDF-FONT-NOTICES.txt") }
    into(layout.buildDirectory.dir("generated/sdkNotices"))
}
val prepareSdk by tasks.registering(Exec::class) {
    inputs.property("gguf", providers.environmentVariable("LI_MOBILE_GGUF").orElse("0"))
    inputs.files(fileTree(rust) {
        include("Cargo.*", "mobile/build.sh", "mobile/vulkan.sh", "runtime/src/*.c", "sdk/src/*.json")
        for (crate in listOf("sdk", "runtime", "retrieval", "tokenizer")) {
            include("$crate/Cargo.toml", "$crate/build.rs", "$crate/src/**/*.rs")
        }
    })
    outputs.dir(generated.resolve("host/uniffi"))
    outputs.dir(generated.resolve("android"))
    commandLine("bash", rust.resolve("mobile/build.sh"), "android", "sdk")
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
    publishing {
        singleVariant("release") {
            withSourcesJar()
            withJavadocJar()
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
    implementation("com.microsoft.onnxruntime:onnxruntime-android:1.20.0")
}

val sdkPublication = publishing.publications.register<MavenPublication>("sdk") {
    groupId = "dev.localintelligence"
    artifactId = "local-intelligence"
    version = "0.2.1"
    afterEvaluate { from(components["release"]) }
    pom {
        name.set("Local Intelligence")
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
providers.environmentVariable("MAVEN_SIGNING_KEY").orNull?.let { key ->
    signing {
        useInMemoryPgpKeys(key, providers.environmentVariable("MAVEN_SIGNING_PASSWORD").orNull)
        sign(sdkPublication.get())
    }
}
