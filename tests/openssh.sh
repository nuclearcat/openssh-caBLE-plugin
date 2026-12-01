#!/bin/sh
# Exercise the distro client, its sk-helper and the provider's C ABI.
set -eu
build=${1:?expected a Cargo debug output directory}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
lib="$tmp/lib/openssh/ssh-phone"
provider="$lib/libssh_phone.so"
mkdir -p "$lib" "$tmp/bin"
install -m 0644 "$build/libssh_phone.so" "$provider"
install -m 0755 "$build/ssh-phone" "$tmp/bin/ssh-phone"
install -m 0755 "$build/examples/test-authenticator" "$lib/ssh-phone-transport"
"$tmp/bin/ssh-phone" setup
"$tmp/bin/ssh-phone" connect -G -F /dev/null localhost > "$tmp/config"
grep -Fqx "securitykeyprovider $provider" "$tmp/config"
ssh-keygen -q -w "$provider" -t ecdsa-sk -O resident -N '' -f "$tmp/identity"
echo 'OpenSSH phone provider integration test' > "$tmp/message"
ssh-keygen -Y sign -w "$provider" -f "$tmp/identity" -n test "$tmp/message"
{ printf 'tester '; cat "$tmp/identity.pub"; } > "$tmp/allowed"
ssh-keygen -Y verify -f "$tmp/allowed" -I tester -n test -s "$tmp/message.sig" < "$tmp/message"
