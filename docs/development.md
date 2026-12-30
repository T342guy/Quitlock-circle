# Development

## Building

You need [Rust](https://rustup.rs) 1.95 or newer and a C compiler, which SQLite is built with.

Until `quitlock-core` is on crates.io ([To do](todo.md#before-the-first-release)), QuitLock's source has to be beside this folder. It is read in place and never changed.

```sh
git clone https://github.com/T342guy/Quitlock ../Quitlock
cargo run -- admin-link
cargo run
```

The image needs no Rust on your computer, only Docker or Podman:

```sh
podman build -t quitlock-circle .
```

Until `quitlock-core` is on crates.io, the build has to see QuitLock's source too. Podman can show it:

```sh
podman build -t quitlock-circle --security-opt label=disable -v "$(realpath ../Quitlock)":/src/Quitlock:ro .
```

To run your own image with `compose.yaml`, put `CIRCLE_IMAGE=localhost/quitlock-circle:latest` in `.env`.

## The simulated phone

QuitLock has a phone without a phone: a command-line program with the app's own rules, for trying a group's server. It needs Java 17 or newer to start.

```sh
cd ../Quitlock/android
./gradlew -q --console=plain :simphone:run --args="http://localhost:8080 Sam"
```

Type `help` there. A first round: `join`, accept Sam in the browser, then `sync`, `accept 1`, `arm`, `exit`, `sync`, and approve it in the browser.

## Tests

```sh
cargo test                         # everything that needs only Rust
node --test tests/js/*.test.js     # what browsers sign, against QuitLock's vectors; Node.js 22 or newer
```

| In | What it tests |
|---|---|
| `src/` | One part alone, beside its code |
| `tests/phones.rs`, `tests/hostile.rs` | A leader, the server and a phone, and what must fail |
| `tests/web.rs` | Every page and form over real HTTP |
| `tests/logs.rs` | That the log names nobody |
| `tests/backup.rs`, `tests/command.rs` | The data folder, and the program itself |
| `tests/real_phone.rs` | The server with QuitLock's real rules on the other side |

The phone in `tests/rig/` speaks the protocol and has no rules, so that a test can put it in any state. What a phone allows is tested only with the real one. That needs Java, so it runs when you ask for it:

```sh
(cd ../Quitlock/android && ./gradlew :simphone:installDist)
export CIRCLE_SIMPHONE="$(realpath ../Quitlock)/android/simphone/build/install/simphone/bin/simphone"
cargo test --test real_phone -- --ignored
```

## Checks

CI runs these on every push, with the tests:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo deny check                   # known faults, licences and sources of what it is built with
python3 scripts/check-docs.py      # links, and headings the code names
```

## The code

| Path | What |
|---|---|
| `src/main.rs` | The commands |
| `src/phone_desk.rs` | Answers phones ([Protocol](protocol.md)) |
| `src/leader_desk.rs` | What leaders do to a phone, with every signature checked |
| `src/store/` | The database: the only place with SQL |
| `src/web/` | The pages. `site.rs` has the rules for every request, `pages.rs` the list of routes, `parts.rs` what pages are made of |
| `src/logs/` | The log, crash dumps and the log stream |
| `assets/` | Styles, fonts and browser scripts, built into the program |
| `containers/`, `Dockerfile`, `compose.yaml` | Running it in containers |
| `systemd/` | Running it without |

The rules for bundles, settings and delays, the format of a phone's messages, and the words for history and changes are not here. They are QuitLock's, in its library `quitlock-core` (`desktop/core` there), feature `circle`.

## The look

It is QuitLock's, described in its `docs/src/dev/look.md`: islands on a darker ground, violet for what holds, orange for what waits, rose for what lowers protection. `assets/base.css` has the same colours under the same names, and `assets/parts.css` the islands, buttons and forms.

- One filled button on a page, for what the page is for.
- Rose is for lowering protection, and for what cannot be undone. Colour never says it alone.
- Everything works without scripts, except signing, which only a browser script can do.

## Releasing

Only the owner does this. A version on crates.io can be withdrawn but never replaced or deleted.

1. Set `version` in `Cargo.toml`, run `cargo build`, and commit both files.
2. Tag it `v` and the version, and push the tag. `release.yml` runs every check, builds the image on an x86-64 and an ARM computer, and publishes it as `ghcr.io/t342guy/quitlock-circle`. A version with a dash, such as `0.2.0-rc1`, does not become `latest`.
3. When that is done: `cargo publish --locked`.

Anyone can check that an image came from here:

```sh
gh attestation verify oci://ghcr.io/t342guy/quitlock-circle:0.1.0 --repo T342guy/Quitlock-circle
```
