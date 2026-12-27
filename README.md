# QuitLock Circle

A server a group runs for itself, so that its leaders can help with each other's [QuitLock](https://quitlock.org) phones from far away.

- **Members join from their own phone,** by typing the group's address. A leader accepts, and the leader becomes a partner on that phone.
- **Leaders see how each phone is doing:** its settings, history, what is waiting, and when it was last heard from.
- **Leaders suggest changes and approve them** from a browser. Each approval is signed there, with a key the server never has.

**The phone stays in charge.** The server keeps reports and passes signed changes along. It cannot apply, loosen or cancel anything. A suggestion does nothing until the member accepts it on the phone, and then QuitLock's own rules and delays apply as always. Leaving takes one tap and nobody's approval.

> [!NOTE]
> The QuitLock app can join a group from the version after 1.0.0-rc4, which is not released yet ([A group's own server](https://quitlock.org/guide/group)). It has been tried on emulators, not yet on a real phone ([Not checked yet](docs/hosting.md#not-checked-yet)).

## Documentation

| Page | For |
|---|---|
| [Hosting](docs/hosting.md) | Running it with Docker or Podman, settings, backups, updates |
| [Protocol](docs/protocol.md) | What the server does with a phone's messages, and leaders' keys |
| [The phone app](docs/phone-app.md) | Where the phone's side is, and what a server can count on |
| [Debugging](docs/debugging.md) | Logs, and what they never hold |
| [Decisions](docs/decisions.md) | Why it is the way it is |
| [To do](docs/todo.md) | What is known to be missing |

## Building

You need QuitLock's source beside this folder, since both use the same rules and messages. It is read in place and never changed. It has to be newer than 1.0.0-rc4, the last version without `android/circle`.

```sh
git clone https://github.com/T342guy/Quitlock ../Quitlock
git -C ../Quitlock checkout 27c7c92     # until a release has android/circle
./gradlew check          # every test, QuitLock's own included; needs Node.js 22 or newer
```

If it is somewhere else, add `-Pquitlock.dir=/path/to/Quitlock`. Gradle needs Java 17 or newer to start, and downloads the Java 27 it builds with.

## Trying it on this computer

```sh
export CIRCLE_ADDRESS=http://localhost:8080 CIRCLE_DATA=/tmp/circle
./gradlew -q :server:run --args=admin-link      # prints a link: open it once the server runs
./gradlew -q :server:run
```

Make your account and your key. Then, in another terminal, a phone:

```sh
./gradlew -q --console=plain :simphone:run --args="http://localhost:8080 Sam"
```

Type `help` there. A first round: `join`, accept Sam in the browser, then `sync`, `accept 1`, `arm`, `exit`, `sync`, and approve it in the browser.

## The code

| Path | What |
|---|---|
| `server/` | The web pages, the phones' endpoint and storage (Ktor, SQLite). Browser scripts are in `server/src/main/resources/web/` |
| `simphone/` | The simulated phone: a test helper and a command-line program |
| `../Quitlock/android/core` | QuitLock's own rules, as `:core` |
| `../Quitlock/android/circle` | Messages between phone and server, and the phone's side of them, as `:protocol` |

## Licence

[AGPL-3.0-or-later](LICENSE). What it uses from QuitLock is GPL-3.0-or-later, and the container has both texts.

You may run it, change it and share it. If you change the server and let others use it, offer them your source: put its address in `CIRCLE_SOURCE`, and every page links to it. An unchanged server already links to this project. Why: [Decisions](docs/decisions.md).
