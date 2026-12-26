package com.localintelligence.speech

import com.facebook.react.BaseReactPackage
import com.facebook.react.bridge.NativeModule
import com.facebook.react.bridge.ReactApplicationContext
import com.facebook.react.module.model.ReactModuleInfo
import com.facebook.react.module.model.ReactModuleInfoProvider

class LocalIntelligenceSpeechPackage : BaseReactPackage() {
    override fun getModule(name: String, reactContext: ReactApplicationContext): NativeModule? =
        if (name == "LocalIntelligenceSpeech") LocalIntelligenceSpeechModule(reactContext) else null

    override fun getReactModuleInfoProvider() = ReactModuleInfoProvider {
        val name = "LocalIntelligenceSpeech"
        mapOf(name to ReactModuleInfo(name, name, false, false, false, false))
    }
}
