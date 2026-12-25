# Decisions

Why things are the way they are, newest first. Dated, so that a reader knows what was true then.

## 2026-12-24: the messages moved to QuitLock

**`protocol/` is now QuitLock's `android/circle`.** The app joins a group with this code, and QuitLock must build on its own, from its own repository. A copy in each could drift apart. So it lives there and is read here in place, as `:core` is. The format is on [QuitLock's page](https://quitlock.org/protocol/group-server), and [Protocol](protocol.md) keeps what only the server does.

The price: a change to the messages is made in QuitLock first, and this project needs a version that has it. The workflows name one in `QUITLOCK_REF`.

## 2026-12-24: the first version

**A server for the group, not a service.** QuitLock relies on no server of its own or anyone else's. A group's own server fits what that rule is for: it is optional, the member joins it, and the phone keeps all authority. QuitLock's invariant "No third-party services" gets this as a named exception. One server is one group, so nobody hosts strangers.

**Leaders' keys stay in the browser.** The server could have held them, which is easier when someone changes computers. Then the host, or anyone who broke in, could approve as any leader. In the browser, the recovery phrase does that job, in the desktop app's form, so a key works in both.

**What the host can still do.** The pages come from the server, so a tampered one could sign something else while a leader has the site open. A browser cannot fully prevent that. It is said plainly in [Hosting](hosting.md) instead.

**An inbox on the phone.** QuitLock holds one waiting change at a time. If a leader's suggestion went straight there, it could block the member's own. So suggestions wait apart until accepted.

**The full history, app names included.** The owner chose to send the server everything a connected computer could read. QuitLock records an app only when it acts on it, and never a site, so the server does not learn those either.

**No alerts, and no remote cancel.** The site shows when a phone was last heard from and draws no conclusion. Cancelling a countdown is the member's own right, on the phone.

**Nickname, title and role.** A group can call its leaders what it likes. The real role is always shown as well, so a title cannot make someone look like an admin.

**One group, leaders added one by one.** Each leader after the first is a separate change, which takes the full delay on an armed phone. A bundle that adds a whole group could come later, as a change to QuitLock's protocol.

**Kotlin and QuitLock's own core.** `android/core` is plain Kotlin, so the server judges a change with the very code the phone does. It is compiled in place from QuitLock's checkout rather than copied, so the two cannot drift apart. After the repository exists, a submodule pinned to a release will take the place of the neighbouring folder.

**SQLite, and pages made on the server.** A group has tens of phones. One file is easy to back up and needs no second container. Pages are plain HTML, which work on any browser, and only signing needs a script. There are no packages from npm.

**AGPL for the server, GPL for the messages.** Chosen by the owner. Running a website is not distributing it, so under the GPL a host could change the server and never say so. The AGPL has them offer the source to the people who use it, who trust it with very private things. It shows nobody that a server was changed, so [trust in the host](hosting.md#before-you-start) still matters. QuitLock's app is GPL and includes the messages between phone and server, so those have the app's licence, and no AGPL terms come with them.

**Rejected: codes by email.** The server would need a mail account, and every member's address. The phone gives the code instead: it already proved who it is.

## Newest versions

*2026-12-24.* The owner keeps this project and QuitLock on the newest stable releases, Java included, and not only the long-term ones. Java 27 gets fixes until Java 28 is out, about March 2027, so it has to move every six months.

- Every version is in `gradle/libs.versions.toml`. Dependabot proposes updates weekly.
- For a new Java, change `java` there, the first line of the `Dockerfile` (`./gradlew :server:container` fails until they match) and `java-version` in both workflows.
- QuitLock has to move at the same time: `:core` and `:protocol` are its code, and both projects build them for the same Java.
