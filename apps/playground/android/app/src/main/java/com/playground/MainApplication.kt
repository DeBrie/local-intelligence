package com.playground

import android.app.Application
import com.localintelligence.speech.LocalIntelligenceSpeechPackage
import com.facebook.react.PackageList
import com.facebook.react.ReactApplication
import com.facebook.react.ReactHost
import com.facebook.react.ReactNativeHost
import com.facebook.react.ReactPackage
import com.facebook.react.defaults.DefaultNewArchitectureEntryPoint.load
import com.facebook.react.defaults.DefaultReactHost.getDefaultReactHost
import com.facebook.react.defaults.DefaultReactNativeHost
import com.facebook.react.soloader.OpenSourceMergedSoMapping
import com.facebook.soloader.SoLoader
import com.localintelligence.core.LocalIntelligenceCorePackage
import com.localintelligence.pii.LocalIntelligencePIIPackage
import com.localintelligence.sentiment.LocalIntelligenceSentimentPackage
import com.localintelligence.semanticsearch.LocalIntelligenceSemanticSearchPackage

class MainApplication : Application(), ReactApplication {

  override val reactNativeHost: ReactNativeHost =
      object : DefaultReactNativeHost(this) {
        override fun getPackages(): List<ReactPackage> =
            PackageList(this).packages.apply {
              // Packages that cannot be autolinked yet can be added manually here, for example:
              add(LocalIntelligenceCorePackage())
              add(LocalIntelligenceSpeechPackage())
              add(LocalIntelligencePIIPackage())
              add(LocalIntelligenceSentimentPackage())
              add(LocalIntelligenceSemanticSearchPackage())
            }

        override fun getJSMainModuleName(): String = "src/main"

        override fun getUseDeveloperSupport(): Boolean =
            BuildConfig.DEBUG && !BuildConfig.APPLICATION_ID.endsWith(".benchmark")

        override val isNewArchEnabled: Boolean = BuildConfig.IS_NEW_ARCHITECTURE_ENABLED
        override val isHermesEnabled: Boolean = BuildConfig.IS_HERMES_ENABLED
      }

  override val reactHost: ReactHost
    get() = getDefaultReactHost(applicationContext, reactNativeHost)

  override fun onCreate() {
    super.onCreate()
    SoLoader.init(this, OpenSourceMergedSoMapping)
    if (BuildConfig.IS_NEW_ARCHITECTURE_ENABLED) {
      // If you opted-in for the New Architecture, we load the native entry point for this app.
      load()
    }
  }
}
