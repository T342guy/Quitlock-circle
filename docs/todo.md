# To do

What is known to be missing, and why it matters. What nobody has tried yet is in [Hosting](hosting.md#not-checked-yet).

## Before the first release

In this order, since each needs the one before:

1. Release QuitLock with its branch `feat/publish-core`, and publish its library: `cargo publish -p quitlock-core`, in its `desktop/`.
2. Here, delete `[patch.crates-io]` and its two lines from `Cargo.toml`, name that version of `quitlock-core` there, and run `cargo build`. CI passes only from then on: it has no QuitLock beside it, and it takes the simulated phone from the release with the same version.
3. Delete what [Development](development.md#building) says is only until then, the note at the top of the [README](../README.md), and this part.
4. [Release](development.md#releasing) it. GitHub keeps a new image private: on the package's page, set it to public.

After that, `release.yml` could publish to crates.io as well, without a stored password. crates.io allows that only for a crate that exists.
