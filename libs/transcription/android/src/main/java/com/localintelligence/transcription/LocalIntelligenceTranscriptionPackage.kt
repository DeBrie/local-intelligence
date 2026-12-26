package com.localintelligence.transcription

import com.facebook.react.BaseReactPackage
import com.facebook.react.bridge.NativeModule
import com.facebook.react.bridge.ReactApplicationContext
import com.facebook.react.module.model.ReactModuleInfo
import com.facebook.react.module.model.ReactModuleInfoProvider

class LocalIntelligenceTranscriptionPackage : BaseReactPackage() {
    override fun getModule(name: String, reactContext: ReactApplicationContext): NativeModule? =
        if (name == "LocalIntelligenceTranscription") LocalIntelligenceTranscriptionModule(reactContext) else null

    override fun getReactModuleInfoProvider() = ReactModuleInfoProvider {
        val name = "LocalIntelligenceTranscription"
        mapOf(name to ReactModuleInfo(name, name, false, false, false, false))
    }
}
