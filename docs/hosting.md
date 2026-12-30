# Hosting

One server is for one group. It needs a computer that stays on, an address of its own such as `quitting.group.com`, and very little else: 256 MB of memory to spare, and a few megabytes of disk for each phone.

## Before you start

**Whoever runs the server is trusted with everything on it.** They can read what every phone reports. They could also change the server to misuse a leader's key while that leader has the site open. So:

- let someone run it whom the whole group trusts, and who is not a member;
- tell members who that is before they join.

What even the host cannot do: change a phone without its member accepting it there, skip a delay, or stop someone from leaving.

## Start

Three ways, all with the same server. Each ends with a link: open it within an hour, choose your name and password, and make your key.

### Docker or Podman, with Compose

```sh
git clone https://github.com/T342guy/Quitlock-circle && cd Quitlock-circle
cp .env.example .env                      # and set CIRCLE_DOMAIN
docker compose up -d                      # or: podman compose up -d
docker compose exec circle quitlock-circle admin-link
```

This runs two containers: the server, from `ghcr.io/t342guy/quitlock-circle`, and Caddy, which gets the HTTPS certificate by itself once the address points at this computer and ports 80 and 443 reach it.

### Podman with systemd

This starts at boot, without Compose. In the same folder:

```sh
mkdir -p ~/.config/containers/systemd
cp containers/quadlet/*.{pod,container,volume} containers/Caddyfile ~/.config/containers/systemd/
cp containers/quadlet/circle.env.example ~/.config/containers/systemd/circle.env     # and change it
systemctl --user daemon-reload
systemctl --user start circle-pod
loginctl enable-linger                    # keep running after you sign out
podman exec circle quitlock-circle admin-link
```

**Ports 80 and 443 without root:** Linux keeps them for root. Allow them with `sudo sysctl net.ipv4.ip_unprivileged_port_start=80`, and put that line in `/etc/sysctl.d/` to keep it.

**Prefer this one for rootless Podman.** With Compose, rootless Podman hides callers' addresses from the server. Wrong passwords are then counted as if they all came from one place, so a stranger's guesses can make a leader wait up to an hour to sign in. Leaders already signed in are not affected.

### Without a container

You need [Rust](https://rustup.rs) and a C compiler to install it, and a web server in front of it for HTTPS. As an ordinary user:

```sh
cargo install --locked quitlock-circle
sudo install -m 755 ~/.cargo/bin/quitlock-circle /usr/local/bin/
```

Then, from [the `systemd` folder](https://github.com/T342guy/Quitlock-circle/tree/main/systemd) of this project, the service and its settings, with a user of its own:

```sh
sudo useradd --system --no-create-home --shell /usr/sbin/nologin quitlock-circle
sudo cp quitlock-circle.service /etc/systemd/system/
sudo cp quitlock-circle.env.example /etc/quitlock-circle.env     # and set CIRCLE_ADDRESS
sudo systemctl enable --now quitlock-circle
```

The other commands, such as `admin-link`, need the same user and settings:

```sh
circle() { sudo systemd-run -q --pipe --uid=quitlock-circle -p EnvironmentFile=/etc/quitlock-circle.env /usr/local/bin/quitlock-circle "$@"; }
circle admin-link
```

With Caddy as the web server, its whole file is this:

```
quitting.group.com {
	reverse_proxy 127.0.0.1:8080
}
```

### Behind a proxy you already have

With Compose, run only the `circle` service and publish its port 8080 to the proxy. Set `CIRCLE_BEHIND_PROXY=yes`, and make sure that:

- the proxy adds the caller's address at the end of `X-Forwarded-For`;
- nobody can reach port 8080 around the proxy;
- the address in the browser is exactly `CIRCLE_ADDRESS`. Forms from any other are refused.

## Settings

| Variable | Default | What |
|---|---|---|
| `CIRCLE_ADDRESS` | none | The address people use, such as `https://quitting.group.com`. Phones and forms are tied to it, so changing it later means everyone joins again |
| `CIRCLE_BEHIND_PROXY` | `no` | `yes` to believe `X-Forwarded-For` |
| `CIRCLE_DATA` | `data`, in the image `/data` | Where everything is kept |
| `CIRCLE_BIND` | `127.0.0.1`, in the image `0.0.0.0` | The interface to listen on |
| `CIRCLE_PORT` | `8080` | The port to listen on |
| `CIRCLE_SOURCE` | this project's page | Where the source of this server is, linked from every page. Set it if you changed the server: [the licence](../README.md#licence) asks you to offer your source to the people who use it |
| `CIRCLE_LOG_STREAM` | off | The address of a [tracemark-server](https://github.com/T342guy/tracemark) to send logs to |
| `CIRCLE_LOG_STREAM_TOKEN` | none | Its token |
| `CIRCLE_LOG` | `info` | How much is logged ([Debugging](debugging.md)) |

The group's name, and whether new phones may ask to join, are on the **Server** page.

## Everyday tasks

| To | Do |
|---|---|
| Add a leader | **Leaders**, **Invite a leader**. Send them the link |
| Let a leader back in | **Leaders**, **Change**, **Make a link** |
| Let a locked-out admin back in | `quitlock-circle admin-link <name>`, the way you made the first link |
| Let a member back in | On their phone: **Get a sign-in code** |
| Remove a phone | At the bottom of its page. Everything it sent is deleted |
| Find a fault | **Server**, **Download server log** |

Members' first leader becomes a partner at once. On an armed phone, each further leader takes the full delay, so let a phone join, and all its leaders be accepted, before it is armed.

## Backups

```sh
docker compose exec circle quitlock-circle backup      # writes to /data/backups while the server runs
docker compose cp circle:/data/backups ./backups
```

A backup holds everything the members reported. Keep it as safe as the server. Leaders' keys are not in it: those are only in their browsers and on paper.

To restore one:

```sh
docker compose stop circle
docker compose run --rm -T circle restore < backups/circle-2026-12-24-120000.db
docker compose start circle
```

| | Podman with systemd | Without a container |
|---|---|---|
| Back up | `podman exec circle quitlock-circle backup` | `circle backup`, into `/var/lib/quitlock-circle/backups` |
| Stop and start | `systemctl --user stop circle-pod`, then `start` | `sudo systemctl stop quitlock-circle`, then `start` |
| Restore | `podman run --rm -i -v circle-data:/data ghcr.io/t342guy/quitlock-circle restore < …` | `circle restore < …` |

What was there before is kept among the backups. Afterwards:

- everyone signs in again;
- a phone that joined since the backup has to join again;
- **a phone that left since then is back on the list,** with what it had sent. Remove it again: that person chose to leave.

## Updates

Back up first. The database is brought up to date at the start, and an older version refuses data from a newer one.

| | |
|---|---|
| Compose | `docker compose pull`, then `docker compose up -d` |
| Podman with systemd | `podman pull ghcr.io/t342guy/quitlock-circle`, then `systemctl --user restart circle-pod` |
| Without a container | `cargo install --locked quitlock-circle`, copy it to `/usr/local/bin/` again, then `sudo systemctl restart quitlock-circle` |

Update often. Everything the server is made of is in the one program, so nothing else on the computer brings it fixes.

## How it is protected

- It runs as an ordinary user without privileges, and can write only to its data folder. The image holds the one program and no shell. The systemd service has the same limits.
- Passwords are hashed with Argon2id. Five wrong tries are free; then each one waits longer, up to an hour.
- Signing in lasts 30 days, or three days without a visit. Signing a change asks for the password again after 15 minutes.
- Links and codes work once, and only their hashes are stored.
- Pages run no script but the server's own, and load nothing from anywhere else.
- What is deleted is overwritten in the database. Backups you made earlier still have it.

## Not checked yet

Tried so far, all on x86-64 Linux: the image with rootless Podman, read-only, through `compose.yaml` with Docker Compose, Caddy and a test certificate, including a backup and its return. The pages, and making, using and restoring a key, in Chromium. The server with QuitLock's simulated phone, and with data from the first version, which was in Kotlin. Nobody has yet tried:

- a real Android phone. The app has joined the Kotlin version from an emulator, on the same computer and without HTTPS;
- Docker itself;
- the image on a real ARM computer. It has started and answered under emulation;
- the systemd files, beyond Podman and systemd reading them without complaint, and whether callers' addresses arrive with the Podman ones;
- a certificate from Let's Encrypt;
- Firefox and Safari. Both say they support what signing needs;
- the publishing workflow.
