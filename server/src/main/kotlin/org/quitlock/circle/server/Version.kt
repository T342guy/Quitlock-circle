/* Which version this is and where its source is, as the build wrote them down (gradle.properties). */
package org.quitlock.circle.server

import java.util.Properties

object Version {
    private val about = Properties().apply { Version::class.java.getResourceAsStream("/circle.properties").use(::load) }

    val NAME: String = about.getProperty("version")

    /** Where the project publishes its source. `CIRCLE_SOURCE` replaces it on a changed server. */
    val SOURCE: String = about.getProperty("source")
}
