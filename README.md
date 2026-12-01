# OpenSSH caBLE plugin

[![Build and test packages](https://github.com/nuclearcat/openssh-caBLE-plugin/actions/workflows/packages.yml/badge.svg)](https://github.com/nuclearcat/openssh-caBLE-plugin/actions/workflows/packages.yml)

**Use your phone as an SSH security key.** Run `ssh-phone connect`, scan the QR code in your terminal, and approve the login on your phone. Your computer keeps a credential handle. Your phone’s passkey authenticator produces the signature.

Install the plugin on the **Linux computer you SSH from**. It works with the distribution’s OpenSSH client. On the server, you only need an OpenSSH version that accepts ECDSA security keys and permission to add a public key to your account.

## Install on Debian or Ubuntu

1. Open the [package builds](https://github.com/nuclearcat/openssh-caBLE-plugin/actions/workflows/packages.yml), select a successful run on `main`, and scroll to **Artifacts**. Sign in to GitHub to download. Tagged versions are also published under [Releases](https://github.com/nuclearcat/openssh-caBLE-plugin/releases).
2. Choose the artifact for your computer and unpack the ZIP. For example, Ubuntu 26.04 on an Intel or AMD 64-bit laptop uses `ubuntu-26.04-amd64`.
3. In the extracted directory, check that the files are intact and were built by this repository’s workflow. The second command needs the [GitHub CLI](https://cli.github.com/):

   ```sh
   sha256sum --check --ignore-missing SHA256SUMS*
   gh attestation verify ./openssh-cable-plugin_*.deb --repo nuclearcat/openssh-caBLE-plugin
   ```

4. Install the package and check that OpenSSH can find the provider:

   ```sh
   sudo apt install ./openssh-cable-plugin_*.deb
   ssh-phone setup
   ```

Packages are built for Debian Bookworm and Trixie, and Ubuntu 22.04, 24.04, 26.04, and 26.10. Each artifact contains a `.deb`, its matching source archive, and their checksums. Only builds of `main` and of version tags are offered for download. Pull requests are built and tested, and their packages are discarded.

## Enroll once, then connect

Use a local interactive terminal. Enable Bluetooth on the computer and phone, keep them near each other, and give both devices network access. The computer needs BlueZ running. The phone needs a passkey authenticator that supports cross-device authentication.

> [!WARNING]
> **Keep the enrollment QR code private.** The QR code is the only thing that ties the new key to your phone. Anyone who captures it, for example over a screen share, a recording, or your shoulder, can scan it first and enroll their own phone. The `.pub` file would then hold their key. Before you copy the `.pub` file to any server, confirm that your own phone asked you to create the passkey and reported success. If it did not, delete both identity files and enroll again.

**1. Create your key.** Run this as your normal user, scan the QR code with your phone, and approve credential creation:

```sh
ssh-phone enroll
```

**2. Authorize it on the server.** Replace `user@host` with your SSH login. This step uses your existing access. If an administrator manages your account, send them the `.pub` file instead.

```sh
ssh-copy-id -i ~/.ssh/id_ecdsa_sk_phone.pub user@host
```

The key is created as `verify-required`, so your phone checks your fingerprint, face, or screen lock for every signature. To make the server reject any signature made without that check, put `verify-required` in front of the key’s line in `~/.ssh/authorized_keys` on the server:

```text
verify-required sk-ecdsa-sha2-nistp256@openssh.com AAAA...
```

**3. Sign in.** Scan the fresh QR code and approve the signing request:

```sh
ssh-phone connect user@host
```

Keep `~/.ssh/id_ecdsa_sk_phone`. OpenSSH needs the credential handle inside it for future logins. Each new enrollment creates a separate credential, even on the same phone. To choose another identity file, set `SSH_PHONE_IDENTITY` for both enrollment and connection. The path must be free of `%` and `${`, which OpenSSH expands.

## If login fails

| What you see | What to check |
| --- | --- |
| `agent refused operation` with plain `ssh` | Try `ssh-phone connect user@host`. It selects the phone provider and bypasses the SSH agent for this connection. |
| `Permission denied (publickey)` before a QR appears | Check that the matching `.pub` key is authorized for that user on that server. |
| The phone stays on “Connecting” | Check Bluetooth on both devices, BlueZ on the computer, and network access on both. Start a fresh attempt and scan its new code. |
| OpenSSH asks `Enter PIN for authenticator` or `Enter PIN for ECDSA-SK key` | Press Enter. Older clients such as OpenSSH 8.9 on Ubuntu 22.04 always ask for a PIN with `verify-required` keys. The phone does the verification, so the PIN is unused. |
| An IDE or scheduled job cannot display the QR | Run the command from a local terminal with a controlling TTY. |

## How it works

OpenSSH loads a Rust security-key provider. Its helper uses the FIDO hybrid transport (caBLE) to contact the authenticator. The QR starts a session, Bluetooth establishes proximity, and an encrypted network tunnel carries the signing request and response. The resulting public key has type `sk-ecdsa-sha2-nistp256@openssh.com`. Resident-key enumeration with `ssh-add -K` is currently unsupported.

To use the provider directly with stock OpenSSH:

```sh
provider=$(ssh-phone provider)
ssh -o "SecurityKeyProvider=$provider" -o IdentityAgent=none -o IdentitiesOnly=yes \
    -i ~/.ssh/id_ecdsa_sk_phone user@host
```

## Build and test

To build a package locally with Docker and Buildx, use the target name for the computer where you will install it. The output goes into `dist/<target>/` and matches the builder’s architecture.

```sh
./build.sh ubuntu-26.04
```

<details>
<summary>Native builds, tests, and offline packages</summary>

Install Rust 1.89 or newer with Cargo (the container uses Rust 1.95), then run:

```sh
sudo apt install build-essential pkg-config libdbus-1-dev openssh-client bluez ca-certificates
make check
make install PREFIX="$HOME/.local"
export PATH="$HOME/.local/bin:$PATH"
```

The integration test enrolls a software authenticator, signs a file with the distribution’s `ssh-keygen`, and verifies the signature. GitHub Actions runs the package build and tests for all six targets on pushes and pull requests. Testing with a physical phone requires a Bluetooth-equipped computer.

For a native `.deb`, install the dependencies in `debian/control`. From a Git checkout, run `make vendor` once online to fetch the locked crates. The source archive delivered with a package already includes them. From the prepared source directory, run:

```sh
dpkg-buildpackage -us -uc -b
```

The package build runs offline. On a release with an older distro compiler, use a suitable rustup toolchain and pass `-Ppkg.openssh-cable-plugin.external-rust` to `dpkg-buildpackage`.

</details>

## License

The project’s own code and documentation use the [Apache License 2.0](LICENSE). The distribution supplies OpenSSH separately under the [OpenSSH licenses](https://github.com/openssh/openssh-portable/blob/master/LICENCE).

The transport executable incorporates [pxp](https://crates.io/crates/pxp/0.1.0), licensed under LGPL-2.1-or-later. The package includes third-party notices under `/usr/share/doc/openssh-cable-plugin/`. The accompanying source archive contains the plugin, dependency sources, and build scripts for rebuilding the transport.
