package org.quitlock.circle.server.store

/** Something the person asked for cannot be done; [message] says why, in words a page can show as they are. */
class PlainProblem(override val message: String) : Exception(message)
