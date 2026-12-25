# Hosting

One server is for one group. It needs a computer that stays on, an address of its own such as `quitting.group.com`, and very little else: half a gigabyte of memory, and a few megabytes of disk for each phone.

## Before you start

**Whoever runs the server is trusted with everything on it.** They can read what every phone reports. They could also change the server to misuse a leader's key while that leader has the site open. So:

- let someone run it whom the whole group trusts, and who is not a member;
- tell members who that is before they join.

What even the host cannot do: change a phone without its member accepting it there, skip a delay, or stop someone from leaving.

## Start

You need the source and its image. Until images are published, build one (Java 17 or newer, and [QuitLock's source](../README.md#building) beside this folder):

```sh
./gradlew :server:container
podman build -t quitlock-circle .        # or: docker build -t localhost/quitlock-circle .
```

### Docker or Podman, with Compose

```sh
cp .env.example .env                      # and set CIRCLE_DOMAIN
docker compose up -d                      # or: podman compose up -d
docker compose exec circle circle admin-link
```

Open the link within an hour, choose your name and password, and make your key. Caddy gets the HTTPS certificate by itself, once the address points at this computer and ports 80 and 443 reach it.

### Podman with systemd

This starts at boot, without Compose:

```sh
mkdir -p ~/.config/containers/systemd
cp containers/quadlet/*.{pod,container,volume} containers/Caddyfile ~/.config/containers/systemd/
cp containers/quadlet/circle.env.example ~/.config/containers/systemd/circle.env     # and change it
systemctl --user daemon-reload
systemctl --user start circle-pod
loginctl enable-linger                    # keep running after you sign out
podman exec circle circle admin-link
```

**Ports 80 and 443 without root:** Linux keeps them for root. Allow them with `sudo sysctl net.ipv4.ip_unprivileged_port_start=80`, and put that line in `/etc/sysctl.d/` to keep it.

**Prefer this one for rootless Podman.** With Compose, rootless Podman hides callers' addresses from the server. Wrong passwords are then counted as if they all came from one place, so a stranger's guesses can make a leader wait up to an hour to sign in. Leaders already signed in are not affected.

### Behind a proxy you already have

Run only the `circle` service, and forward the address to its port 8080. Set `CIRCLE_BEHIND_PROXY=yes`, and make sure that:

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
| `CIRCLE_LOG_STREAM` | off | A [tracemark-server](https://github.com/T342guy/tracemark) to send logs to |
| `CIRCLE_LOG_STREAM_TOKEN` | none | Its token |
| `TRACEMARK_LOG` | `info` | How much is logged ([Debugging](debugging.md)) |

The group's name, and whether new phones may ask to join, are on the **Server** page.

## Everyday tasks

| To | Do |
|---|---|
| Add a leader | **Leaders**, **Invite a leader**. Send them the link |
| Let a leader back in | **Leaders**, **Change**, **Make a link** |
| Let a locked-out admin back in | `circle admin-link <name>` in the container |
| Let a member back in | On their phone: **Get a sign-in code** |
| Remove a phone | At the bottom of its page. Everything it sent is deleted |
| Find a fault | **Server**, **Download server log** |

Members' first leader becomes a partner at once. On an armed phone, each further leader takes the full delay, so let a phone join, and all its leaders be accepted, before it is armed.

## Backups

```sh
docker compose exec circle circle backup      # writes to /data/backups while the server runs
docker compose cp circle:/data/backups ./backups
```

A backup holds everything the members reported. Keep it as safe as the server. Leaders' keys are not in it: those are only in their browsers and on paper.

To restore one:

```sh
docker compose stop circle
docker compose run --rm -T circle restore < backups/circle-2026-12-24-120000.db
docker compose start circle
```

With systemd, the same is `systemctl --user stop circle-pod`, then `podman run --rm -i -v circle-data:/data localhost/quitlock-circle restore < …`, then `systemctl --user start circle-pod`.

What was there before is kept in `/data/backups`. Afterwards:

- everyone signs in again;
- a phone that joined since the backup has to join again;
- **a phone that left since then is back on the list,** with what it had sent. Remove it again: that person chose to leave.

## Updates

Back up, get the new source or image, build if need be, and run `docker compose up -d` again. The database is brought up to date at the start. An older version refuses data from a newer one.

Update often. The server runs on the newest Java, whose fixes stop when the next one is out, every six months.

## How it is protected

- The container runs as an ordinary user, with a read-only system and no privileges. Only `/data` can be written.
- Passwords are hashed with Argon2id. Five wrong tries are free; then each one waits longer, up to an hour.
- Signing in lasts 30 days, or three days without a visit. Signing a change asks for the password again after 15 minutes.
- Links and codes work once, and only their hashes are stored.
- Pages run no script but the server's own, and load nothing from anywhere else.
- What is deleted is overwritten in the database. Backups you made earlier still have it.

## Not checked yet

Tried so far: the image on x86-64 Linux with rootless Podman, through `compose.yaml` with Docker Compose, with Caddy and a test certificate, including a backup and its return. The pages in Brave (Chromium). Nobody has yet tried:

- Docker itself;
- the image on a real ARM computer. It has run only under emulation;
- the systemd files, beyond Podman reading them without complaint, and whether callers' addresses arrive that way;
- a certificate from Let's Encrypt;
- Firefox and Safari. Both say they support what signing needs;
- the publishing workflow;
- a real Android phone. The app has joined from an emulator, on the same computer and without HTTPS.
