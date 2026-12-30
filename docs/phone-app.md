# The phone app

QuitLock's Android app can join a group in every version after 1.0.0-rc4. QuitLock's book explains it for the person holding the phone, in [A group's own server](https://quitlock.org/guide/group). This page is for people working on the server.

## Where the phone's side is

| In QuitLock | What |
|---|---|
| `android/circle` | The messages, the link key, the inbox and its checks, with no Android or server code |
| `android/app`: `Circle.kt`, `CircleStore.kt`, `CircleTransport.kt` | What the app supplies to `PhoneLink`: what it says of itself, storage, and the one place that opens a connection |
| `android/app`: `GroupActivity.kt`, `GroupViews.kt` | **Join a group** and **Your group** |

The [simulated phone](development.md#the-simulated-phone), QuitLock's `android/simphone`, uses the same `PhoneLink`, so a test with it is a test of the phone's rules. It is not a test of the app: that has its own, in QuitLock's `GroupTest.kt`.

## What a server can count on

- **When it hears from a phone:** when the app is opened, soon after something leaders act on changes, and about every 15 minutes otherwise. Android may stretch that to hours while a phone sleeps, so a long silence means nothing.
- **How long a phone waits:** at most 2 MiB of answer, no redirects, and a time limit on the whole message. A slow or oversized answer counts as none.
- **What people are asked to do:** open QuitLock. The phone shows no notification for something new in its inbox.
- **The address:** `https`, reachable from anywhere. A release build takes no plain `http`, and a dev build only to its own computer. A certificate the phone does not trust already is refused.

## What must not change under released phones

A phone in someone's hand may stay on its version for a long time. So a changed meaning gets a new `v`. A field that a phone does not know is ignored, and an item of a kind it does not know is left out without an answer, so the server must not wait for one ([Protocol](protocol.md)).
