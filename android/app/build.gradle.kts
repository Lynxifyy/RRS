plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

android {
    namespace = "dev.rrs.studio"
    compileSdk = 35

    defaultConfig {
        applicationId = "dev.rrs.studio"
        minSdk = 24
        targetSdk = 35
        versionCode = 2
        versionName = "1.1.0"
        ndk {
            // x86_64 for the emulator, arm64-v8a for tablets and phones.
            abiFilters += listOf("arm64-v8a", "x86_64")
        }
    }

    val releaseStore = System.getenv("RRS_KEYSTORE")
    val releaseStorePassword = System.getenv("RRS_KEYSTORE_PASSWORD")
    val releaseKeyAlias = System.getenv("RRS_KEY_ALIAS") ?: "rrs"
    val releaseKeyPassword = System.getenv("RRS_KEY_PASSWORD")

    buildTypes {
        debug {
            applicationIdSuffix = ".debug"
            versionNameSuffix = "-debug"
        }
        release {
            isMinifyEnabled = false
            // Use the real release key when the environment provides one; fall
            // back to the debug key so a fresh clone can still build an APK.
            signingConfig = if (releaseStore != null && releaseStorePassword != null) {
                signingConfigs.create("release") {
                    storeFile = file(releaseStore)
                    storePassword = releaseStorePassword
                    keyAlias = releaseKeyAlias
                    keyPassword = releaseKeyPassword ?: releaseStorePassword
                }
            } else {
                signingConfigs.getByName("debug")
            }
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro"
            )
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }

    packaging {
        jniLibs {
            useLegacyPackaging = false
        }
    }

    buildFeatures {
        buildConfig = true
    }
}

dependencies {
    implementation("androidx.core:core-ktx:1.13.1")
    implementation("androidx.appcompat:appcompat:1.7.0")
    implementation("androidx.activity:activity-ktx:1.9.2")
}
