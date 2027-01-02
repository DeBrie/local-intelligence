pluginManagement {
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}

dependencyResolutionManagement {
    repositories {
        exclusiveContent {
            forRepository { maven { url = uri("../build/gguf-release/consumer") } }
            filter { includeGroup("dev.localintelligence") }
        }
        google()
        mavenCentral()
    }
}

rootProject.name = "gguf-smoke"
