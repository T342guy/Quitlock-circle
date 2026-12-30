# QuitLock Circle

A server a group runs for itself, so that its leaders can help with each other's [QuitLock](https://quitlock.org) phones from far away.

- **Members join from their own phone,** by typing the group's address. A leader accepts, and the leader becomes a partner on that phone.
- **Leaders see how each phone is doing:** its settings, history, what is waiting, and when it was last heard from.
- **Leaders suggest changes and approve them** from a browser. Each approval is signed there, with a key the server never has.

**The phone stays in charge.** The server keeps reports and passes signed changes along. It cannot apply, loosen or cancel anything. A suggestion does nothing until the member accepts it on the phone, and then QuitLock's own rules and delays apply as always. Leaving takes one tap and nobody's approval.

> [!NOTE]
> Nothing is released yet, neither the image nor the crate below. Until then, [build it from source](docs/development.md#building). It has been tried with emulators, not yet with a real phone ([Not checked yet](docs/hosting.md#not-checked-yet)).

## Install

It is one program that keeps everything in one folder. A group of tens of phones needs hardly any computer: it uses a few megabytes of memory.

**With Docker or Podman,** HTTPS included:

```sh
git clone https://github.com/T342guy/Quitlock-circle && cd Quitlock-circle
cp .env.example .env                      # and set CIRCLE_DOMAIN
docker compose up -d                      # or: podman compose up -d
docker compose exec circle quitlock-circle admin-link
```

**With Cargo,** behind a web server you already have:

```sh
cargo install --locked quitlock-circle    # needs a C compiler too, for SQLite
```

[Hosting](docs/hosting.md) has the rest: settings, a systemd service, backups and updates. Read its first part before you start, since whoever runs the server is trusted with everything on it.

## Trying it on this computer

```sh
export CIRCLE_ADDRESS=http://localhost:8080 CIRCLE_DATA=/tmp/circle
quitlock-circle admin-link                # prints a link: open it once the server runs
quitlock-circle
```

Make your account and your key. To join with a phone that is not one, see [The simulated phone](docs/development.md#the-simulated-phone).

## Documentation

| Page | For |
|---|---|
| [Hosting](docs/hosting.md) | Running it, settings, backups, updates |
| [Development](docs/development.md) | Building, tests, where things are, releasing |
| [Protocol](docs/protocol.md) | What the server does with a phone's messages, and leaders' keys |
| [The phone app](docs/phone-app.md) | Where the phone's side is, and what a server can count on |
| [Debugging](docs/debugging.md) | Logs, and what they never hold |
| [Decisions](docs/decisions.md) | Why it is the way it is |
| [To do](docs/todo.md) | What is known to be missing |

## Licence

[AGPL-3.0-or-later](LICENSE). What it uses from QuitLock is GPL-3.0-or-later, and the image has the text of every licence in `/licenses`.

You may run it, change it and share it. If you change the server and let others use it, offer them your source: put its address in `CIRCLE_SOURCE`, and every page links to it. An unchanged server already links to this project. Why: [Decisions](docs/decisions.md).
