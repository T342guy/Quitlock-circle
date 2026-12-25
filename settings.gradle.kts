pluginManagement {
    repositories {
        mavenCentral()
        gradlePluginPortal()
    }
}

plugins {
    // Downloads the Java version in gradle/libs.versions.toml when this computer lacks it.
    id("org.gradle.toolchains.foojay-resolver-convention") version "1.0.0"
}

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        mavenCentral()
        // Tracemark (logging) is published through JitPack. Only its group may
        // come from there, so no other dependency can be swapped in by it.
        maven("https://jitpack.io") {
            content { includeGroup("com.github.T342guy.tracemark") }
        }
    }
}

rootProject.name = "quitlock-circle"

include(":simphone", ":server")

// QuitLock's own rules, and the messages between a phone and this server, used
// where they are and never copied, so the server and the phone cannot disagree
// about what a change does or what a message says (docs/decisions.md).
val quitlockDir = file(providers.gradleProperty("quitlock.dir").get())
require(quitlockDir.resolve("android/core/build.gradle.kts").isFile) {
    "QuitLock's source is not at $quitlockDir. Check it out there, or set quitlock.dir (README.md, \"Building\")."
}
require(quitlockDir.resolve("android/circle/build.gradle.kts").isFile) {
    "QuitLock's source at $quitlockDir has no android/circle. This needs a version after 1.0.0-rc4 (README.md, \"Building\")."
}
include(":core", ":protocol")
project(":core").projectDir = quitlockDir.resolve("android/core")
project(":protocol").projectDir = quitlockDir.resolve("android/circle")
