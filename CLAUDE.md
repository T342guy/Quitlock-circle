# CLAUDE.md

Guidance for AI coding agents, and a quick start for anyone, working in this repository. The pages in `docs/` have the detail; when this file disagrees with them, they win.

## What this is

QuitLock Circle is a self-hosted server for a group that uses [QuitLock](https://quitlock.org). Read `README.md`, `docs/protocol.md` and QuitLock's `docs/src/protocol/group-server.md` first. It handles very private information about people who trusted a group with it. Work carefully.

## Hard rules

1. **The phone decides.** Nothing here may apply, loosen or cancel a change. What the server sends reaches QuitLock's acceptance path only after the member accepts it on the phone. The one exception adds leaders' signatures to the exact change already waiting there (QuitLock's `docs/src/protocol/group-server.md`, "On the phone").
2. **Joining is the member's own act, and leaving works at once,** without approval, and deletes the phone's data from the server.
3. **Leaders' private keys never reach the server.** They are made and used in the browser, and the recovery phrase is shown only there.
4. **Every signature is verified before it is stored,** and everything that comes back from a browser is checked again, as if it had been made up.
5. **Names are for reading.** Decide by account ID, role and key, never by nickname or title. The real role always shows (`Names.full`).
6. **QuitLock's source is read, never written.** `:core` is its `android/core` and `:protocol` its `android/circle`, in place. A rule about bundles, configs or delays, and a message's format, comes from there: never copy one here. A change to them is a change to QuitLock, made there, and released phones must keep working.
7. **QuitLock's invariants hold** (its `docs/src/design/invariants.md`). There are no alerts, no remote cancel and no reports of what someone browses. If a task seems to need one weakened, stop and ask the owner.
8. **Everything here is AGPL-3.0-or-later; QuitLock, `:protocol` included, is GPL-3.0-or-later.** Never move code from here into QuitLock unless the owner wrote it or its author agrees.
9. **Never commit keys, tokens, databases or `.env` files.** Test keys come from public labels (`SimKey`).

## Writing code

- Concise and readable over clever. Each file starts with a comment saying what it is for. Comment the why.
- Files stay under about 800 lines, split by responsibility.
- Text people read is plain English in sentence case: what happened, and what to do next. History, settings and refusals use the same words as QuitLock's app (`server/.../words/`).
- The look is QuitLock's (its `docs/src/dev/look.md`): one filled button a page, brick only for lowering protection or what cannot be undone, never colour alone.
- Browser scripts are plain JavaScript modules, with no build step and no packages. Every page works without them, except signing.
- SQL values are always bound. A change to the database is a new step in `Migrations.kt`; a released step is never edited.
- A version is changed in `gradle/libs.versions.toml` only, and stays at the newest stable release (`docs/decisions.md`, "Newest versions").

## Logging

[Tracemark](https://github.com/T342guy/tracemark), with one logger per file: `private val trace = logger("Name")`. Log decisions and their reason, with IDs, counts and codes as fields. **Never log** a nickname, alias, password, cookie, invite or join code, signature, key, payload, address, or anything a phone reported. `redact` in `Logs.kt` is only a safety net. Details: `docs/debugging.md`.

## Checks before you finish

```sh
./gradlew check :server:container     # all tests, QuitLock's shared vectors, the browser scripts
python3 scripts/test-counts.py        # how many tests ran, were skipped and failed
python3 scripts/check-docs.py         # links, and headings the code names
```

For a change to a page, open it: in light and dark, and at phone width. For a change to the container files, build and run the image. If you cannot run a check, say so. Never claim one passed when it did not run. What nobody has tried yet is listed in `docs/hosting.md`, "Not checked yet".

## Commits

[Conventional Commits](https://www.conventionalcommits.org/), as in QuitLock: `feat(server): …`, `fix(web): …`, `docs(hosting): …`. Commit or push only when asked.
