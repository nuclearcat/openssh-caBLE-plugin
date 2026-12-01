PREFIX ?= /usr/local
CARGO_TARGET_DIR ?= $(CURDIR)/target
export CARGO_TARGET_DIR
CARGO ?= cargo
# Keep the v9 build separate so Cargo never overwrites the v10 shared object.
ABI9_DIR = $(CARGO_TARGET_DIR)/abi9

.PHONY: all check install vendor
all:
	$(CARGO) build --locked --release
	$(CARGO) build --locked --release --lib --features abi9 --target-dir "$(ABI9_DIR)"
	$(CARGO) build --locked --release --manifest-path transport/Cargo.toml

check:
	$(CARGO) test --locked
	$(CARGO) build --locked --lib --bins --example test-authenticator
	$(CARGO) build --locked --lib --features abi9 --target-dir "$(ABI9_DIR)"
	tests/openssh.sh "$(CARGO_TARGET_DIR)/debug" "$(ABI9_DIR)/debug"
	$(CARGO) test --locked --manifest-path transport/Cargo.toml

vendor:
	cargo vendor --locked --versioned-dirs --sync transport/Cargo.toml vendor

install: all
	install -D -m 0755 "$(CARGO_TARGET_DIR)/release/ssh-phone" "$(DESTDIR)$(PREFIX)/bin/ssh-phone"
	install -D -m 0644 "$(CARGO_TARGET_DIR)/release/libssh_phone.so" "$(DESTDIR)$(PREFIX)/lib/openssh/ssh-phone/libssh_phone_abi10.so"
	install -m 0644 "$(ABI9_DIR)/release/libssh_phone.so" "$(DESTDIR)$(PREFIX)/lib/openssh/ssh-phone/libssh_phone_abi9.so"
	install -m 0755 "$(CARGO_TARGET_DIR)/release/ssh-phone-transport" "$(DESTDIR)$(PREFIX)/lib/openssh/ssh-phone/ssh-phone-transport"
	provider=$$("$(DESTDIR)$(PREFIX)/bin/ssh-phone" provider) && ln -sfn "$${provider##*/}" "$(DESTDIR)$(PREFIX)/lib/openssh/ssh-phone/libssh_phone.so"
