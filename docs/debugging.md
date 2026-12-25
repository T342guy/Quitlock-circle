# Debugging

The server logs with [Tracemark](https://github.com/T342guy/tracemark).

## Reading the log

- **Now:** `docker compose logs -f circle`, or `podman logs -f circle`.
- **The last 2000 lines, with counters and threads:** **Server**, **Download server log**.
- **After a crash:** a dump in `Documents/` in the data folder. The newest five are kept.

`TRACEMARK_LOG` says how much: `debug` for everything, or by name, such as `info,PhoneDesk=debug`. Every page and message is a span at `debug`.

People and phones appear by ID. A phone's is under **Debug** on its page ("Phone's ID in the server log"), and a leader's is in the address of their page.

| Logger | What it tells |
|---|---|
| `Main` | Starting and stopping, and settings that need care |
| `PhoneDesk` | Each sync, and messages refused and why |
| `LeaderDesk` | Phones accepted, changes approved, signatures that did not verify |
| `web.Site` | Pages that failed, forms refused |
| `Backup` | A backup put back |
| `store.*` | What was stored: accounts, links, phones, items, answers |
| `circle.PhoneLink` | The phone's side, in the app and the simulated phone |

## What is never logged

Nicknames, aliases, passwords, cookies, links, codes, signatures, keys, payloads, callers' addresses, and anything a phone reported. Tests read the log and look for them (`logsNameNobodyAndHoldNoSecret`, `webLogsNameNobody`). The route of a page is logged as its pattern, `/invite/{token}`, and never as it was asked for.

A proxy in front may keep its own log of addresses and callers. The Caddyfile here turns none on.

## A phone's app log

The server cannot fetch one. The member sends it, or accepts a leader's request for it. The newest five of each phone are on its page. QuitLock's own rules say what is in them.
