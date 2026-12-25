/* Settings from environment variables, and what is said when one is wrong. */
package org.quitlock.circle.server

import kotlin.test.Test
import kotlin.test.assertContains
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse

class SettingsTest {
    private fun settings(vararg more: Pair<String, String>) =
        Settings.from(mapOf("CIRCLE_ADDRESS" to "https://quitting.group.com") + more)

    @Test
    fun theSourceIsTheProjectsUnlessTheHostSaysOtherwise() {
        assertContains(settings().source, "https://")
        assertFalse("\$" in Version.SOURCE + Version.NAME, "the build filled them in")
        assertEquals(settings().source, settings("CIRCLE_SOURCE" to " ").source)
        assertEquals("https://example.com/our-circle", settings("CIRCLE_SOURCE" to "https://example.com/our-circle").source)
    }

    @Test
    fun theSourceMustBeAWebAddress() {
        for (bad in listOf("javascript:alert(1)", "example.com/circle", "file:///etc/passwd", "https://", "not a link")) {
            val problem = assertFailsWith<Settings.Problem>(bad) { settings("CIRCLE_SOURCE" to bad) }
            assertContains(problem.message.orEmpty(), "CIRCLE_SOURCE")
        }
    }
}
