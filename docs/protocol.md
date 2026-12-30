# Protocol

What a phone and a group's server say to each other is defined in QuitLock's book, in [Group server](https://quitlock.org/protocol/group-server): the signed messages, the replies, names and roles, and the rules the phone keeps. QuitLock has the code for both sides: the phone's in Kotlin (`android/circle`), and the server's in Rust (`desktop/core/src/circle`), which this server uses. Shared test vectors hold the two to the same bytes.

This page has what only the server does.

## A phone's message

`src/phone_desk.rs` answers it, in this order:

1. **It reads the message.** Anything that is not one, or whose signature is wrong, gets `400` and changes nothing.
2. **It checks where and when it was meant for:** this server (`wrong_server`), and a `seq` above the last one from this phone (`stale`). A request to join has no last one, so its `seq` must be within a day of the server's clock.
3. **It checks how often:** 10 requests to join an hour from one address, 120 messages a minute from one phone, and 50 phones asking at a time (`too_many`).
4. **It does what was asked,** and keeps what the phone said in one step, so half a message is never stored.

Until a leader accepts a phone, the server keeps its request and the time it was last heard from, and nothing else.

## Leaders' keys

A key is an ordinary QuitLock key: 32 random bytes as an Ed25519 seed, with a recovery phrase of 24 words in the same form as the desktop app's. The browser keeps it so that scripts can sign with it but not read it.

To register the public half, the browser signs `QuitLock circle key v1`, a zero byte, the server's name, a space and the account's ID. That shows it holds the key, and the signature is good for nothing else.
