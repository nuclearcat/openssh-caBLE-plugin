# openssh-caBLE-plugin

Use a nearby phone as an ECDSA security key with the distribution's OpenSSH
client. The Rust provider implements the OpenSSH security-key ABI. A Rust
helper uses the `pxp` library for the FIDO hybrid transport and `qrcode`
for the terminal QR code. Install the plugin on the client computer.
The server needs an OpenSSH version that accepts `sk-ecdsa-sha2-nistp256@openssh.com`.

## Debian and Ubuntu packages

Run the builder on a machine with Docker and the Buildx plugin. It compiles
against the selected release's libraries inside its official base image.
The first build downloads the images, distribution packages and locked Cargo
dependencies. The resulting package matches the builder's native architecture.

```sh
./build.sh debian-trixie
sudo apt install ./dist/debian-trixie/openssh-cable-plugin_*.deb
```

| Distribution | Build targets |
| --- | --- |
| Debian stable and LTS | `debian-trixie`, `debian-bookworm` |
| Ubuntu in standard support | `ubuntu-22.04`, `ubuntu-24.04`, `ubuntu-26.04`, `ubuntu-26.10` |

For a native binary package, install the build dependencies from
`debian/control` (including Cargo and rustc 1.89 or newer). Prepare the
locked dependencies once while online, then build as your normal user:

```sh
make vendor
dpkg-buildpackage -us -uc -b
```

Include the generated `vendor/` directory when preparing an offline source
tree. The Debian build uses these sources for both Rust manifests. On releases
with an older distro compiler, use a suitable rustup toolchain and run
`dpkg-buildpackage -Ppkg.openssh-cable-plugin.external-rust -us -uc -b`.

## Build from source

Install a Rust toolchain (1.95 is used for packages), make, a C compiler,
pkg-config, and the D-Bus development files. On Debian or Ubuntu:

```sh
sudo apt install build-essential pkg-config libdbus-1-dev openssh-client bluez ca-certificates
make install PREFIX="$HOME/.local"
export PATH="$HOME/.local/bin:$PATH"
```

## Enroll and connect

Run these commands in a local terminal on a computer with Bluetooth enabled
and BlueZ running. The phone needs a compatible passkey authenticator.
Both devices need network access to the hybrid tunnel service.

```sh
ssh-phone setup
ssh-phone enroll
ssh-copy-id -i ~/.ssh/id_ecdsa_sk_phone.pub user@host
ssh-phone connect user@host
```

Scan the QR code and approve the request on the phone. Each enrollment
creates a new credential. Keep the local identity file as well as the public
key. OpenSSH uses the credential handle in the identity file when signing.
Set `SSH_PHONE_IDENTITY` to select a different identity file. Paths containing
`%` or `${` are rejected because OpenSSH expands them when loading identities. Resident key
enumeration with `ssh-add -K` is currently unsupported.

The CLI runs the installed `ssh-keygen` and `ssh`. To use the packaged
provider directly, for example:

```sh
provider=$(ssh-phone provider)
ssh-keygen -w "$provider" -t ecdsa-sk -O resident -f ~/.ssh/id_ecdsa_sk_phone
ssh -o "SecurityKeyProvider=$provider" -o IdentityAgent=none -o IdentitiesOnly=yes -i ~/.ssh/id_ecdsa_sk_phone user@host
```
