# Publishing a version

## Every time

1. Set the new version in `Cargo.toml` (`[workspace.package]`) and run `cargo check`, so that `Cargo.lock` follows.
2. Commit, then push **only the tag**: `git tag v2.8.0 && git push origin v2.8.0`.
3. The workflow `release-ota.yml` tests, builds, signs and publishes. Computers on the "stable" channel are offered the version once the release exists. Without a release they are offered nothing.
4. When the release is there with its files: `git push origin main`.

The order matters while computers with version 2.7.1 exist. Their updater follows `main` and not the releases. If `main` is ahead of the newest release, it installs the new scripts together with the old programs. For the same reason, keep work in progress on another branch than `main`.

Two channels exist, chosen in Settings, Software Update:

| Channel | What it offers | Signature |
|---|---|---|
| stable (default) | the newest GitHub release | tested, once a key has been set up (below) |
| edge | every commit on `main` | none, only the checksum if there is a build |

A stable update never installs a lower version than the one that is there.

## Once: the signing key

Until this is done, updates are protected by a checksum only: it finds a damaged download, but not a changed release. With a key, a computer refuses every stable version that you did not sign.

Do this on your own computer. The private key must never be in the repository.

1. Create the key, without a passphrase because the workflow cannot type one:

   ```
   ssh-keygen -t ed25519 -N "" -C vetraos-updates -f vetraos-update-key
   ```

2. Keep `vetraos-update-key` (the private part) in your password manager. **If it is lost, computers that already know the key accept no further stable updates.**
3. On GitHub: Settings, Secrets and variables, Actions, New repository secret. Name: `UPDATE_SIGNING_KEY`. Value: the whole content of `vetraos-update-key`.
4. Put the public part into `os/mkosi.extra/usr/share/vibeos/update-signers`, as one line that starts with `vetraos`:

   ```
   vetraos ssh-ed25519 AAAA...
   ```

5. Commit that file and publish a version. From the next version on, computers with this file insist on the signature.

To change the key later: add the new public key as a second line, publish a version signed with the **old** key, and only then change the secret.

## What is signed

`SHA256SUMS` holds the checksum of the programs and the full commit id. The updater downloads exactly that commit, so the signature also covers the scripts and settings that come from the source.
