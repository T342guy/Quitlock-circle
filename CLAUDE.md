# CLAUDE.md

Guidance for AI coding agents, and a quick start for anyone, working in this repository. The pages in `docs/` have the detail; when this file disagrees with them, they win.

## What this is

QuitLock Circle is a self-hosted server for a group that uses [QuitLock](https://quitlock.org). Read `README.md`, `docs/protocol.md` and QuitLock's `docs/src/protocol/group-server.md` first. It handles very private information about people who trusted a group with it. Work carefully.

## Hard rules

1. **The phone decides.** Nothing here may apply, loosen or cancel a change. What the server sends reaches QuitLock's acceptance path only after the member accepts it on the phone. The one exception adds leaders' signatures to the exact change already waiting there (QuitLock's `docs/src/protocol/group-server.md`, "On the phone").
2. **Joining is the member's own act, and leaving works at once,** without approval, and deletes the phone's data from the server.
3. **Leaders' private keys never reach the server.** They are made and used in the browser, and the recovery phrase is shown only there.
4. **Every signature is verified before it is stored,** and everything that comes back from a browser is checked again, as if it had been made up.
5. **Names are for reading.** Decide by account ID, role and key, never by nickname or title. The real role always shows (`full_name`).
6. **QuitLock's source is read, never written.** `quitlock-core` is its `desktop/core`, with the feature `circle`. A rule about bundles, configs or delays, and a message's format, comes from there: never copy one here. A change to them is a change to QuitLock, made there, and released phones must keep working.
7. **QuitLock's invariants hold** (its `docs/src/design/invariants.md`). There are no alerts, no remote cancel and no reports of what someone browses. If a task seems to need one weakened, stop and ask the owner.
8. **Everything here is AGPL-3.0-or-later; QuitLock, `quitlock-core` included, is GPL-3.0-or-later.** Never move code from here into QuitLock unless the owner wrote it or its author agrees.
9. **Never commit keys, tokens, databases or `.env` files.** Test keys come from public labels (`TestKey`).

## Writing code

- Concise and readable over clever. Each file starts with a comment saying what it is for. Comment the why.
- Files stay under about 800 lines, split by responsibility.
- Text people read is plain English in sentence case: what happened, and what to do next. History, settings and refusals use QuitLock's own words, from `quitlock-core`. The few that are only ours are in `src/web/words.rs`.
- The look is QuitLock's (its `docs/src/dev/look.md`): one filled button a page, rose only for lowering protection or what cannot be undone, never colour alone. Colours are the names in `assets/base.css`, never values.
- Pages are functions from a visit to an answer, in `src/web/`. The content policy blocks styles and scripts inside a page.
- Browser scripts are plain JavaScript modules in `assets/`, with no build step and no packages. Every page works without them, except signing.
- SQL values are always bound. SQL is only in `src/store/`. A change to the database is a new step in `migrations.rs`; a released step is never edited.
- An error a person can act on is a `Problem::Plain` with the words they will read.
- Libraries stay at the newest stable release (`docs/decisions.md`, "Newest versions"). A new one needs a reason, and `cargo deny check` has to pass.

## Logging

`tracing`, with the module as the name. Log decisions and their reason, with IDs, counts and codes as fields. **Never log** a nickname, alias, password, cookie, invite or join code, signature, key, payload, address, or anything a phone reported. `REDACTED` in `src/logs/mod.rs` is only a safety net. Details: `docs/debugging.md`.

## Checks before you finish

```sh
cargo fmt --check && cargo clippy --all-targets -- -D warnings
cargo test                            # says how many ran, were ignored and failed
node --test tests/js/*.test.js        # what browsers sign, against QuitLock's vectors
python3 scripts/check-docs.py         # links, and headings the code names
```

For a change to what a phone sends or gets, also run the real phone (`docs/development.md`, "Tests"): `tests/real_phone.rs` is ignored otherwise.

For a change to a page, open it: in light and dark, and at phone width. For a change to the container files, build and run the image. If you cannot run a check, say so. Never claim one passed when it did not run. What nobody has tried yet is listed in `docs/hosting.md`, "Not checked yet".

## Commits

[Conventional Commits](https://www.conventionalcommits.org/), as in QuitLock: `feat(server): …`, `fix(web): …`, `docs(hosting): …`. Commit or push only when asked.
