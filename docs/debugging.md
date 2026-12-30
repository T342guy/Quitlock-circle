# Debugging

## Reading the log

- **Now:** `docker compose logs -f circle`, `podman logs -f circle`, or `journalctl -fu quitlock-circle`.
- **The last 2000 lines, with counters:** **Server**, **Download server log**.
- **After a crash:** a dump in `crashes/` in the data folder. The newest five are kept.

`CIRCLE_LOG` says how much: `debug` for everything, or by name, such as `info,phone_desk=debug`. The names are the ones in the log. At `debug`, every page and message is a line, with how long it took.

People and phones appear by ID. A phone's is under **Debug** on its page ("Phone's ID in the server log"), and a leader's is in the address of their page.

| Name | What it tells |
|---|---|
| `main` | Starting and stopping, and settings that need care |
| `phone_desk` | Each sync, and messages refused and why |
| `leader_desk` | Phones accepted, changes approved, signatures that did not verify |
| `site` | Pages that failed, forms refused |
| `backup` | A backup put back |
| `database`, `migrations` | Opening the data, and bringing it up to date |
| `accounts`, `access`, `phones`, `mailbox` | What was stored: accounts, links, phones, items and answers |
| `crash` | Where the program failed |

## Sending it elsewhere

`CIRCLE_LOG_STREAM` sends each line to a [tracemark-server](https://github.com/T342guy/tracemark), or to anything else that takes OTLP over HTTP as JSON. The server never waits for it: when the other side is slow, lines are dropped and counted.

## What is never logged

Nicknames, aliases, passwords, cookies, links, codes, signatures, keys, payloads, callers' addresses, and anything a phone reported. A test does a bit of everything, then reads the log and looks for them (`tests/logs.rs`). The route of a page is logged as its pattern, `/invite/{token}`, and never as it was asked for. What the libraries underneath write is not logged at all, since they do not know this rule.

A proxy in front may keep its own log of addresses and callers. The Caddyfile here turns none on.

## A phone's app log

The server cannot fetch one. The member sends it, or accepts a leader's request for it. The newest five of each phone are on its page. QuitLock's own rules say what is in them.
