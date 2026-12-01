# TODO

Lower-priority items from the security review of 2026-12-02.

- **`crypto-bigint` 0.5.5 timing side channels (RUSTSEC-2026-0387).** It stays in both lockfiles through `p256` 0.13, which `pxp` 0.1.0 requires. The fix is in `crypto-bigint` 0.7.6, which needs `p256` 0.14. The provider uses it only on public data. In the transport its only secret is the single-use QR key. Move to `p256` 0.14 in the provider and pick up a `pxp` release that does the same.
- **Pin Docker base images by digest.** `Dockerfile` and `build.sh` select `rust:1.95.0-slim-bookworm`, `debian:*-slim` and `ubuntu:*` by tag. The GitHub Actions are already pinned by commit.
- **`pxp` honours unauthenticated L2CAP offers.** It reads a Bluetooth L2CAP channel offer from the advertisement suffix, which is outside the authenticated 20 bytes, even when the QR code asks for `CloudAssistedOnly`. Someone in radio range can make a login fail. They cannot read or forge anything, because the Noise handshake still needs the QR secret. Report it upstream at linux-credentials/libwebauthn.
- **Document synced passkeys.** Phone passkeys are usually synced to the phone vendor’s cloud account, so this key is not bound to one device the way a USB security key is. Say so in the README.
- **Test `snow` 0.10.2 with a physical phone.** The update moved the Noise handshake to a newer P-256 implementation. The automated tests use a software authenticator and do not cover it.
