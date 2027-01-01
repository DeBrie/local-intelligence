import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.library")
    id("org.jetbrains.kotlin.android")
}

val chatEngine = providers.gradleProperty("localIntelligenceChatEngine").orElse("mediapipe").get()
require(chatEngine in setOf("mediapipe", "litertlm")) {
    "localIntelligenceChatEngine must be mediapipe or litertlm"
}

android {
    namespace = "com.localintelligence.chat"
    compileSdk = 35
    sourceSets["main"].java.srcDir("src/$chatEngine/java")
    if (chatEngine == "litertlm") {
        sourceSets["androidTest"].java.srcDir("src/litertlmAndroidTest/java")
        defaultConfig.testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }

    defaultConfig {
        minSdk = 24
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

kotlin {
    compilerOptions {
        jvmTarget.set(JvmTarget.JVM_17)
    }
}

dependencies {
    implementation("com.facebook.react:react-android")
    if (chatEngine == "litertlm") {
        implementation("com.google.ai.edge.litertlm:litertlm-android:0.21.0")
        androidTestImplementation("androidx.test:runner:1.6.2")
    } else {
        implementation("com.google.mediapipe:tasks-genai:0.10.35")
    }
    testImplementation("junit:junit:4.13.2")
}
