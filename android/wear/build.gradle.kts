// SPDX-License-Identifier: Apache-2.0
// The small app for watches with Wear OS. Besides what Android itself has, it needs two parts for the tile and for the values on the watch face.
plugins {
    id("com.android.application")
}

android {
    namespace = "io.github.ericcurtin.paceborne.watch"
    compileSdk = 36
    defaultConfig {
        applicationId = "io.github.ericcurtin.paceborne.watch"
        // Wear OS 3.
        minSdk = 30
        targetSdk = 36
        versionCode = providers.gradleProperty("versionCode").get().toInt()
        versionName = providers.gradleProperty("versionName").get()
    }
    buildTypes {
        getByName("release") {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    packaging {
        resources.excludes += setOf("META-INF/*.version", "kotlin/**", "DebugProbesKt.bin")
    }
    lint {
        checkReleaseBuilds = false
    }
}

dependencies {
    implementation("androidx.wear.tiles:tiles:1.6.2")
    implementation("androidx.wear.protolayout:protolayout:1.4.2")
    implementation("androidx.wear.watchface:watchface-complications-data-source:1.3.0")
    implementation("androidx.concurrent:concurrent-futures:1.3.0")
}
