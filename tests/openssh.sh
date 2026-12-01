#!/bin/sh
# Exercise the distro client, its sk-helper and the provider's C ABI.
set -eu
build=${1:?expected a Cargo debug output directory}
abi9=${2:?expected an ABI v9 debug output directory}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
lib="$tmp/lib/openssh/ssh-phone"
store="$tmp/store"
mkdir -p "$lib" "$tmp/bin" "$store"
install -m 0644 "$build/libssh_phone.so" "$store/libssh_phone_abi10.so"
install -m 0644 "$abi9/libssh_phone.so" "$store/libssh_phone_abi9.so"
for name in libssh_phone_abi9.so libssh_phone_abi10.so; do
    ln -s "$store/$name" "$lib/$name"
done
cli="$tmp/bin/ssh-phone"
install -m 0755 "$build/ssh-phone" "$cli"
install -m 0755 "$build/examples/test-authenticator" "$lib/ssh-phone-transport"
# A helper beside the symlink cannot be found by the loaded provider.
if "$cli" setup 2>"$tmp/error"; then exit 1; fi
grep -F 'ssh-phone-transport' "$tmp/error"
mv "$lib/ssh-phone-transport" "$store/ssh-phone-transport"
"$cli" setup
case "$(ssh -V 2>&1)" in
    OpenSSH_8.9*|OpenSSH_9.0p*) name=libssh_phone_abi9.so ;;
    *) name=libssh_phone_abi10.so ;;
esac
provider=$(realpath "$store/$name")
test "$("$cli" provider)" = "$provider"
"$cli" connect -G -F /dev/null localhost > "$tmp/config"
grep -Fqx "securitykeyprovider $provider" "$tmp/config"
for operation in enroll 'connect localhost'; do
    for path in '100%done/id' '${HOME}/id'; do
        if SSH_PHONE_IDENTITY="$tmp/$path" "$cli" $operation 2>"$tmp/error"; then exit 1; fi
        grep -F 'choose another SSH_PHONE_IDENTITY' "$tmp/error" >/dev/null
    done
done
ssh-keygen -q -w "$provider" -t ecdsa-sk -O resident -O verify-required -N '' -f "$tmp/identity"
echo 'OpenSSH phone provider integration test' > "$tmp/message"
ssh-keygen -Y sign -w "$provider" -f "$tmp/identity" -n test "$tmp/message"
{ printf 'tester '; cat "$tmp/identity.pub"; } > "$tmp/allowed"
ssh-keygen -Y verify -f "$tmp/allowed" -I tester -n test -s "$tmp/message.sig" < "$tmp/message"

printf '#!/bin/sh\nexit 42\n' > "$store/ssh-phone-transport"
if ssh-keygen -q -w "$provider" -t ecdsa-sk -N '' -f "$tmp/failed" 2>"$tmp/error"; then exit 1; fi
grep -F 'exit status: 42' "$tmp/error"
if PATH="$tmp/bin" "$cli" connect localhost 2>"$tmp/error"; then exit 1; fi
grep -F 'cannot run ssh' "$tmp/error"
printf '#!/bin/sh\necho OpenSSH_9.0p1 >&2\n' > "$tmp/bin/ssh"
chmod +x "$tmp/bin/ssh"
test "$(PATH="$tmp/bin" "$cli" provider)" = "$(realpath "$store/libssh_phone_abi9.so")"
if PATH="$tmp/bin" "$cli" enroll 2>"$tmp/error"; then exit 1; fi
grep -F 'cannot run ssh-keygen' "$tmp/error"
