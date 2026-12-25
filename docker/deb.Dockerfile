# Builds the Linux packages (docker/deb.sh) on the oldest system they are for:
# Ubuntu 24.04, the first with Libadwaita 1.5. What is built here also runs on
# newer ones (Debian 13, Ubuntu 26.04), not the other way round.
FROM rust:1-trixie AS rust
FROM ubuntu:24.04
COPY --from=rust /usr/local/rustup /usr/local/rustup
COPY --from=rust /usr/local/cargo /usr/local/cargo
ENV RUSTUP_HOME=/usr/local/rustup CARGO_HOME=/usr/local/cargo PATH=/usr/local/cargo/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
RUN apt-get update && apt-get install -y --no-install-recommends \
      build-essential pkg-config ca-certificates git dpkg-dev desktop-file-utils libgtk-4-dev libadwaita-1-dev \
    && rm -rf /var/lib/apt/lists/*
