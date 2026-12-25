# Protocol

What a phone and a group's server say to each other. The code is `protocol/`, which the Android app can use as it is. QuitLock's own bundles are carried unchanged: their format and rules are [QuitLock's](https://quitlock.org).

The phone always calls. The server never connects to a phone, and nothing here needs push messages.

## Signed messages

A phone sends `POST https://<server>/phone` with one message as the body:

| Bytes | What |
|---|---|
| 4 | `QLC1` |
| 32 | The link key: an Ed25519 public key |
| 64 | The signature |
| rest | The payload, canonical JSON (as in QuitLock's bundles) |

The signature is over `QuitLock circle v1`, a zero byte, and the payload exactly as sent. A message is at most 2 MiB; a request to join, 16 KiB.

**The link key** is made on the phone, a new one for each group it joins. It signs reports only. It is not a QuitLock key, and the prefix differs from the one for bundles, so nothing signed with it can ever change a phone.

The server answers `200` with canonical JSON. The answer is not signed: HTTPS says who it is from, and it holds nothing the phone trusts without checking. Anything that is not a message gets `400`.

## Requests

```json
{"body":{},"device_id":"<32 hex>","op":"sync","seq":1800000000000,"server":"quitting.group.com","v":1}
```

- **`server`** is the name the phone was given. A message for one server is refused by any other (`wrong_server`).
- **`seq`** rises with every message. The phone uses its clock, or one more than the last number if that is higher, and stores it before sending. The server refuses a number that is not higher than the last one (`stale`), so a copied message is worth nothing.

| `op` | `body` | Answer |
|---|---|---|
| `join` | `alias`, `device` | `asked` |
| `sync` | `overview`, `history`, `waiting`, `answers`, `now` | `synced`, or `asked` until a leader accepts |
| `sign_in_code` | none | `sign_in_code` |
| `send_log` | `lines` | `done` |
| `leave` | none | `done` |

In `sync`:

- **`history`** has the event log's lines from the first one the server lacks, exactly as stored, so the server can check their hash chain. A page at a time: the phone syncs again while there is more.
- **`waiting`** is the envelope of the change waiting for approval on the phone, as hex, or absent.
- **`answers`** say what the member did with items: `{"code":"delayed","item":"<id>","step":"accepted"}`. `step` is `accepted`, `declined` or `failed`. `code` is the effect, or QuitLock's result code.
- **`now`** is the phone's clock. The server shows how far off it is.

Before a leader accepts, a sync sends no history, and the server keeps nothing but the time.

## The overview

| Field | What |
|---|---|
| `app_version`, `build` | QuitLock's version, and `release` or `dev` |
| `device` | `maker`, `model`, `system`, and `details`: a list of `name` and `value`, such as the security patch, free storage and battery. Never a serial number, an account or a list of apps |
| `status` | QuitLock's own [status response](https://quitlock.org), unchanged |
| `config` | The whole config in force |
| `last_error` | Why the last sync failed, if it did |

This is all the server is told. As everywhere in QuitLock, an app is named only when QuitLock acts on it, and sites that were visited are never recorded at all.

## Replies

`{"reply":"<name>","v":1, …}`

| `reply` | Fields |
|---|---|
| `asked` | `group`. A leader has not answered yet |
| `synced` | `group`, `alias`, `leaders`, `items`, `signatures`, `history_from` |
| `sign_in_code` | `alias`, `code`, `expires`. Works once, for an hour, to set a password on the website |
| `done` | none |
| `refused` | `why`: `unknown_phone`, `alias_taken`, `alias_invalid`, `closed`, `too_many`, `stale` or `wrong_server` |

- **`leaders`:** each with `id`, `nickname`, `title`, `role` and `public_key`.
- **`items`:** what the group sent and the member has not answered. `kind` is `add_leader` (a `key_add` bundle for that leader's own key, signed by it), `suggestion` (a `config` bundle that names the config it `replaces`, signed or not) or `log_request`. `from` is a leader's `id`, or absent when the member made it on the website.
- **`signatures`:** the change waiting on the phone with leaders' signatures it lacks, or absent.
- **`unknown_phone`** means declined or removed. The phone ends the link.

A field a version does not know is ignored. A changed meaning gets a new `v`.

## Names and roles

A person is shown as **Dana · Youth pastor (Leader)**: nickname, title, and the role in brackets whenever the title says anything else. The roles are `admin`, `leader` and `member`.

- A nickname is at most 32 characters, a title 40. Both need a letter or a digit. Characters that are invisible or turn text around are refused, by the server and again by the phone.
- No two people have nicknames that differ only in case, spaces or lookalike forms (Unicode NFKC).
- After a rename the phone shows "Danielle, formerly Dana".
- Names decide nothing. A phone checks keys, and shows the fingerprint beside the name.

## On the phone

`PhoneLink` keeps these rules, for the app and the simulated phone alike:

1. **What the server sends waits in an inbox.** It does not reach QuitLock's acceptance path, and does not take the place of the one change that can wait there, until the member accepts it with their phone PIN or password.
2. **It is checked before it is shown.** It must be for this phone, not expired, and what it says it is. Every signature on it must be from a leader's key and verify. Anything else is answered as `failed` and never shown.
3. **Leaders' signatures are the one exception to 1.** They are added without asking, but only to the change already waiting on the phone, compared byte for byte. The member approved that change themself.
4. **Accepting changes no rule.** QuitLock then judges the bundle as if it had come over USB: who must approve, and how long it waits.
5. **Leaving works at once,** whether or not the server can be reached. Partners stay partners, since removing one loosens protection.

## Becoming a partner

QuitLock's `key_add` must be signed by the key it adds. So a leader's click on **Accept** signs one for that phone in the browser, and the phone's member approves it.

- **The first partner** needs only the owner, and applies at once.
- **Each one after that** loosens protection. On an armed phone it needs the present partners and the full delay, one at a time. Before arming there is no delay, so a group should join first and arm second.

## Leaders' keys

A key is an ordinary QuitLock key: 32 random bytes as an Ed25519 seed, with a recovery phrase of 24 words in the same form as the desktop app's. The browser keeps it so that scripts can sign with it but not read it.

To register the public half, the browser signs `QuitLock circle key v1`, a zero byte, the server's name, a space and the account's ID. That shows it holds the key, and the signature is good for nothing else.
