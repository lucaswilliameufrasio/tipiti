plugins {
  id("com.android.application")
  id("org.jetbrains.kotlin.android")
  id("com.margelo.nitroui")
}

android {
  namespace = "app.tipiti"
  compileSdk = 36
  ndkVersion = "29.0.14206865"
  defaultConfig {
    applicationId = "app.tipiti"
    minSdk = 26
    targetSdk = 36
    versionCode = providers.environmentVariable("TIPITI_VERSION_CODE").orNull?.toInt() ?: 1
    versionName = providers.environmentVariable("TIPITI_VERSION").orNull ?: "1.0"
  }
  signingConfigs {
    getByName("debug") {
      storeFile = file("debug.keystore")
      storePassword = "android"
      keyAlias = "androiddebugkey"
      keyPassword = "android"
    }
  }
  buildTypes {
    getByName("debug") {
      signingConfig = signingConfigs.getByName("debug")
    }
    getByName("release") {
      isMinifyEnabled = true
      isShrinkResources = true
      proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
      // Local test builds stay installable. Public builds are signed separately.
      if (!providers.environmentVariable("TIPITI_VERSION").isPresent) {
        signingConfig = signingConfigs.getByName("debug")
      }
    }
  }
}

dependencies {
  val runtime = project(":runtime")
  implementation(runtime)
}
