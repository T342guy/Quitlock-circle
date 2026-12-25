/* The server's settings, from environment variables (docs/hosting.md, "Settings"). */
package org.quitlock.circle.server

import org.quitlock.circle.protocol.ServerAddress
import java.net.URI
import java.nio.file.Path

data class Settings(
    /** What people and phones type to reach this server. */
    val address: ServerAddress,
    val data: Path,
    /** The interface to listen on. */
    val bind: String = "127.0.0.1",
    val port: Int = 8080,
    /** Whether a reverse proxy in front says who is calling (`X-Forwarded-For`). */
    val behindProxy: Boolean = false,
    /** A tracemark-server to stream logs to, and its token. Off when null. */
    val logStream: String? = null,
    val logStreamToken: String? = null,
    /**
     * Where the source of this very server is. The licence asks whoever runs a
     * changed one to offer its source to the people who use it.
     */
    val source: String = Version.SOURCE,
) {
    /** Cookies are marked Secure except when trying the server out on this computer. */
    val secure: Boolean get() = address.url.startsWith("https://")

    class Problem(message: String) : Exception(message)

    companion object {
        /** Settings from [env]. Throws [Problem], in plain words, when one is missing or wrong. */
        fun from(env: Map<String, String>): Settings {
            fun value(name: String) = env["CIRCLE_$name"]?.trim()?.ifEmpty { null }
            val typed = value("ADDRESS")
                ?: throw Problem("Set CIRCLE_ADDRESS to the address people will use, such as https://quitting.group.com.")
            return Settings(
                address = ServerAddress.parse(typed)
                    ?: throw Problem("CIRCLE_ADDRESS is not an address this server can use: $typed. It must be https, except for http://localhost."),
                data = dataIn(env),
                bind = value("BIND") ?: "127.0.0.1",
                port = value("PORT")?.let { it.toIntOrNull()?.takeIf { port -> port in 1..65535 } ?: throw Problem("CIRCLE_PORT is not a port: $it.") } ?: 8080,
                behindProxy = value("BEHIND_PROXY")?.let(::yesOrNo) ?: false,
                logStream = value("LOG_STREAM"),
                logStreamToken = value("LOG_STREAM_TOKEN"),
                source = value("SOURCE")?.let(::webAddress) ?: Version.SOURCE,
            )
        }

        /** Where everything is kept. All that `backup` and `restore` need to know. */
        fun dataIn(env: Map<String, String>): Path = Path.of(env["CIRCLE_DATA"]?.trim()?.ifEmpty { null } ?: "data")

        /** [text] if it is a link a page can show, and not something else a browser would run. */
        private fun webAddress(text: String): String {
            val uri = runCatching { URI(text) }.getOrNull()
            if (uri?.scheme?.lowercase() !in listOf("https", "http") || uri?.host == null) {
                throw Problem("CIRCLE_SOURCE is not a web address: $text. It should lead to the source of this server, such as https://example.com/our-circle.")
            }
            return text
        }

        private fun yesOrNo(text: String): Boolean = when (text.lowercase()) {
            "yes", "true", "1", "on" -> true
            "no", "false", "0", "off" -> false
            else -> throw Problem("CIRCLE_BEHIND_PROXY must be yes or no, not $text.")
        }
    }
}
