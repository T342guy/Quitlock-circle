/* The words a phone's history gets on the website. */
package org.quitlock.circle.server

import org.quitlock.circle.protocol.Item
import org.quitlock.circle.protocol.LinkEvent
import org.quitlock.circle.server.words.EventWords
import org.quitlock.core.CanonicalJson
import org.quitlock.core.Json
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse

class EventWordsTest {
    private fun words(step: LinkEvent, item: Item.Kind? = null): String {
        val about = if (item == null) "" else """"item":"${item.wire}","""
        val line = """{"data":{$about"step":"${step.wire}"},"kind":"group"}"""
        return EventWords.describe(CanonicalJson.parse(line.toByteArray()) as Json.Obj)
    }

    @Test
    fun whatHappenedWithTheGroupIsSaid() {
        assertEquals("Joined a group", words(LinkEvent.JOINED))
        assertEquals("Left the group", words(LinkEvent.LEFT))
        assertEquals("The group declined or removed this phone", words(LinkEvent.ENDED))
        assertEquals("Accepted from the group: a suggested change", words(LinkEvent.ACCEPTED, Item.Kind.SUGGESTION))
        assertEquals("Declined from the group: a leader as a partner", words(LinkEvent.DECLINED, Item.Kind.ADD_LEADER))
    }

    /** A step or a kind of item that the phone gains needs its words here as well. */
    @Test
    fun everyStepAndItemHasWordsOfItsOwn() {
        assertEquals(LinkEvent.entries.size, LinkEvent.entries.map { words(it, Item.Kind.SUGGESTION) }.toSet().size)
        for (kind in Item.Kind.entries) assertFalse(kind.wire in words(LinkEvent.ACCEPTED, kind), kind.wire)
    }
}
