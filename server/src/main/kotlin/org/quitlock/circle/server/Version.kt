package org.quitlock.circle.server

object Version {
    /** The build's version, written into the jar (server/build.gradle.kts), or "dev". */
    val NAME: String = Version::class.java.`package`?.implementationVersion ?: "dev"
}
