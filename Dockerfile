ARG BASE_IMAGE=debian:trixie-slim
FROM rust:1.95.0-slim-bookworm AS toolchain
FROM ${BASE_IMAGE} AS builder
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
        build-essential ca-certificates debhelper dpkg-dev libdbus-1-dev openssh-client pkg-config \
    && rm -rf /var/lib/apt/lists/*
COPY --from=toolchain /usr/local/rustup /usr/local/rustup
COPY --from=toolchain /usr/local/cargo/bin /usr/local/cargo/bin
ENV RUSTUP_HOME=/usr/local/rustup CARGO_HOME=/usr/local/cargo PATH=/usr/local/cargo/bin:$PATH
WORKDIR /build/source
COPY Cargo.toml Cargo.lock Makefile ./
COPY src ./src
COPY transport ./transport
RUN make vendor
COPY . .
ARG TARGET
RUN --network=none suffix=$(printf %s "$TARGET" | tr -d -) \
    && sed -i "1s/) /~${suffix}) /" debian/changelog \
    && mkdir /out \
    && tar -czf /out/openssh-cable-plugin-source.tar.gz --transform='flags=r;s,^,openssh-cable-plugin/,' \
        Cargo.toml Cargo.lock src examples tests transport vendor debian Dockerfile Makefile build.sh README.md LICENSE \
    && DEB_BUILD_PROFILES=pkg.openssh-cable-plugin.external-rust DEB_BUILD_OPTIONS=noautodbgsym dpkg-buildpackage -us -uc -b \
    && cp ../openssh-cable-plugin_*.deb /out/
FROM scratch AS package
COPY --from=builder /out/ /
