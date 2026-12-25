# The phone app

What QuitLock's Android app needs, to join a group. None of this exists yet. The simulated phone (`simphone/`) already does all of it at a command line, through the same `PhoneLink`.

## What is ready

`:protocol` has the messages, the link key, the inbox and its checks, with no Android or server code, and is built for Java 17. The app supplies:

| Interface | From the app |
|---|---|
| `PhoneSide` | `BundleProcessor` for offers and approvals, `EventLog` for history, and `Links.kt`'s status as it is. `simphone/.../SimPhone.kt` shows how little that takes |
| `LinkStore` | Storage for one `LinkState`. The link key's seed is in it, so it goes where the phone's other secrets are |
| `Transport` | An HTTPS `POST`. Read at most 2 MiB of the answer, with timeouts, and follow no redirects |

`PhoneLink.accept` hashes a PIN and is slow on purpose: call it off the main thread.

## Screens

**Settings, Join a group**
1. The address. `ServerAddress.parse` says whether it is one.
2. An alias, and **exactly what the group will see:** the overview page, filled in with this phone's own details, and the history. Say that leaders can read it, and that whoever hosts the server can too.
3. **Ask to join**, then the join code in large type: "Read this to your leader."

**Your group**
- The group's name, the alias, when it last synced, and the last error in words.
- **The inbox.** Each item says who it is from (name, title, role and fingerprint), what changes (`ConfigDiff`, as the waiting card shows it), whether it applies at once or waits, and their note. **Accept** asks for the phone PIN or password. **Decline** does not.
- **Get a sign-in code**, **Send app log to my group**, **Sync now**.
- **Leave**, with one confirmation and no PIN: "Your group stops seeing this phone, and its server deletes what it has. Your partners stay your partners."

**People** shows each partner's name, title and role beside the fingerprint, and "Danielle, formerly Dana" after a rename. A partner who is in no group shows as now.

**Setup** offers to join before arming, and says why: on an armed phone, each leader after the first waits out the full delay.

## Syncing

- When the app opens, when something changes that leaders act on (a change waiting, a countdown), and with the periodic self-check otherwise. The server shows "last heard from" and nothing more.
- A failed sync changes nothing on the phone. Protection never depends on the server.
- Leaving, and QuitLock's own removal, tell the server if they can and go on if they cannot.

## What it changes in QuitLock

- **Networking code in the app,** for the first time in a release build. `scripts/check-invariants.sh` has to allow the one file that does it, in the same change, and nothing else.
- The invariant "No third-party services" names a group's own server as an exception.
- The privacy text, the threat model and "Connecting" describe it.
- `Device` comes from `Tracemark.deviceInfo()`, without the device's own name, which often has a person's name in it.
