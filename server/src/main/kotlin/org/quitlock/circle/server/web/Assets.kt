/* The files a page loads, read from the jar once. Nothing else can be asked for. */
package org.quitlock.circle.server.web

import io.ktor.http.ContentType
import org.quitlock.core.sha256

class Asset(val path: String, val type: ContentType, val bytes: ByteArray, val lasting: Boolean) {
    val tag: String = "\"${sha256(bytes).toHex().take(32)}\""
}

object Assets {
    private val SCRIPT = ContentType.Text.JavaScript
    private val FONT = ContentType("font", "ttf")

    val icon = load("icon.svg", ContentType.Image.SVG)
    val all: List<Asset> = listOf(
        icon,
        load("style.css", ContentType.Text.CSS),
        load("circle.js", SCRIPT),
        load("keys.js", SCRIPT),
        load("phrase.js", SCRIPT),
        load("words.js", SCRIPT),
        load("fonts/AtkinsonHyperlegibleNext-Regular.ttf", FONT),
        load("fonts/AtkinsonHyperlegibleNext-SemiBold.ttf", FONT),
        load("fonts/AtkinsonHyperlegibleNext-Bold.ttf", FONT),
        load("fonts/AtkinsonHyperlegibleMono-Medium.ttf", FONT),
    )

    private fun load(path: String, type: ContentType): Asset {
        val file = checkNotNull(Assets::class.java.getResourceAsStream("/web/$path")) { "$path is not in the jar" }
        return Asset(path, type, file.use { it.readBytes() }, lasting = type == FONT)
    }
}
