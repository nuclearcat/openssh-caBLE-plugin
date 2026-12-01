PREFIX ?= /usr/local
CARGO_TARGET_DIR ?= $(CURDIR)/target
export CARGO_TARGET_DIR

# Ubuntu 22.04 uses version 9 of the provider ABI. The enrollment and
# signature structures and functions used here have the same layout in v10.
ifneq (,$(filter OpenSSH_8.9%,$(shell ssh -V 2>&1)))
PROVIDER_FLAGS := --features openssh-8-9
endif

.PHONY: all check install
all:
	cargo build --locked --release $(PROVIDER_FLAGS)
	cargo build --locked --release --manifest-path transport/Cargo.toml

check:
	cargo test --locked $(PROVIDER_FLAGS)
	cargo build --locked $(PROVIDER_FLAGS) --lib --bins --example test-authenticator
	tests/openssh.sh "$(CARGO_TARGET_DIR)/debug"
	cargo test --locked --manifest-path transport/Cargo.toml

install: all
	install -D -m 0755 "$(CARGO_TARGET_DIR)/release/ssh-phone" "$(DESTDIR)$(PREFIX)/bin/ssh-phone"
	install -D -m 0644 "$(CARGO_TARGET_DIR)/release/libssh_phone.so" "$(DESTDIR)$(PREFIX)/lib/openssh/ssh-phone/libssh_phone.so"
	install -m 0755 "$(CARGO_TARGET_DIR)/release/ssh-phone-transport" "$(DESTDIR)$(PREFIX)/lib/openssh/ssh-phone/ssh-phone-transport"
