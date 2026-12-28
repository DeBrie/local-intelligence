package com.playground

import android.os.Bundle
import java.io.File
import java.io.IOException

import com.facebook.react.ReactActivity
import com.facebook.react.ReactActivityDelegate
import com.facebook.react.defaults.DefaultNewArchitectureEntryPoint.fabricEnabled
import com.facebook.react.defaults.DefaultReactActivityDelegate

class MainActivity : ReactActivity() {

  /**
   * Returns the name of the main component registered from JavaScript. This is used to schedule
   * rendering of the component.
   */
  override fun getMainComponentName(): String = "Playground"

  /**
   * Returns the instance of the [ReactActivityDelegate]. We use [DefaultReactActivityDelegate]
   * which allows you to enable New Architecture with a single boolean flags [fabricEnabled]
   */
  override fun createReactActivityDelegate(): ReactActivityDelegate =
      object : DefaultReactActivityDelegate(this, mainComponentName, fabricEnabled) {
          override fun getLaunchOptions(): Bundle {
              // SDK file APIs need real filesystem paths, not APK asset URIs.
              val directory = File(cacheDir, "samples")
              try {
                  directory.mkdirs()
                  for (name in assets.list("").orEmpty()) {
                      if (name.substringAfterLast('.') !in setOf("png", "jpg", "wav")) continue
                      assets.open(name).use { input ->
                          File(directory, name).outputStream().use { input.copyTo(it) }
                      }
                  }
              } catch (error: IOException) {
                  android.util.Log.w("Playground", "Cannot prepare demo files", error)
                  return Bundle()
              }
              return Bundle().apply {
                  putString("samples", directory.absolutePath)
                  putString("modelRoot", File(noBackupFilesDir, "models").absolutePath)
              }
          }
      }
}
