# To do

What is known to be missing, and why it matters. What nobody has tried yet is in [Hosting](hosting.md#not-checked-yet).

## Move to QuitLock 1.0.0-rc5

The server does not build against it. Until then the workflows use an older QuitLock (`QUITLOCK_REF`), and a phone on 1.0.0-rc5 is only partly understood:

- **Connecting over Wi-Fi** (`connect.wifi`). The settings page does not show it, and the editor leaves it out of what it suggests. From reading the code: accepting a suggestion would then turn Wi-Fi off on a phone that has it on. Needs a field in `ChangePages.kt` and words in `ConfigWords.kt`.
- **Apps with a VPN** (the reason `vpn` for a suspended app). Needs words in `EventWords.kt`.
- **The screen lock as the owner's approval.** The history shows the bare name `screen_lock`, and an approval given that way like any other. Needs words in `EventWords.kt`, the same as in QuitLock's app.

Then move `QUITLOCK_REF` in `ci.yml` and `image.yml`, and the checkout in the README, to a QuitLock that has all three. The simulated phone already needs one (`SimPhone.kt` takes a proof), so push them together: with the old `QUITLOCK_REF` the build fails.
