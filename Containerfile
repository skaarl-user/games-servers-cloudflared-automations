# The development container. It builds, tests, and runs the core and the command-line interface.
# It operates with rootless Podman and with Docker. The commands are in docs/setup/development.md.
#
# A Linux container cannot test the Windows installer. release.yml does this.

FROM docker.io/library/ubuntu:26.04@sha256:a8417def3fc37c2d8cf513fe69ef871d415a45a27847779fae461c5047710edd

# `bubblewrap` isolates the game servers (ADR 0011).
# `gcc-mingw-w64-x86-64` compiles the C code of the dependencies when we examine the code for Windows.
RUN apt-get update \
  && apt-get install --yes --no-install-recommends \
    bubblewrap \
    ca-certificates \
    curl \
    gcc \
    gcc-mingw-w64-x86-64 \
    git \
    jq \
    libc6-dev \
    rustup \
    shellcheck \
    xz-utils \
  && rm -rf /var/lib/apt/lists/*

# All users of the container can write here, because Podman and Docker can start it with a different user.
ENV CARGO_HOME=/opt/cargo RUSTUP_HOME=/opt/rustup
ENV PATH=/opt/cargo/bin:$PATH

# rust-toolchain.toml is the only location of the Rust version. The first use of `cargo` installs this version.
COPY rust-toolchain.toml /opt/
WORKDIR /opt
RUN cargo --version

# These publishers supply a checksum for each file. A changed file stops the build.
RUN set -eu; \
  get() { \
    curl --proto '=https' --tlsv1.2 --fail --silent --show-error --location --output archive "$1"; \
    echo "$2  archive" | sha256sum --check --quiet; \
    tar --extract --file archive --directory /usr/local/bin --no-anchored --transform 's|.*/||' "$3"; \
    rm archive; \
  }; \
  get https://github.com/EmbarkStudios/cargo-deny/releases/download/0.22.3/cargo-deny-0.22.3-x86_64-unknown-linux-musl.tar.gz \
    f035cdae94653ba549241b4ef9e442b35649e9f7f5c1ee462381571763a9ff8c cargo-deny; \
  get https://github.com/rust-secure-code/cargo-auditable/releases/download/v0.7.8/cargo-auditable-x86_64-unknown-linux-gnu.tar.xz \
    b45933cd4e6ad7be0b70bf62de81efd7ff33c6d254bfba059137aa0a6a9b6783 cargo-auditable; \
  get https://github.com/CycloneDX/cyclonedx-rust-cargo/releases/download/cargo-cyclonedx-0.5.9/cargo-cyclonedx-x86_64-unknown-linux-gnu.tar.xz \
    fb8dbee9f182173e062a64a387b21a0badc6fab8b2abf9294973f012972bf6d8 cargo-cyclonedx; \
  get https://github.com/rhysd/actionlint/releases/download/v1.7.12/actionlint_1.7.12_linux_amd64.tar.gz \
    8aca8db96f1b94770f1b0d72b6dddcb1ebb8123cb3712530b08cc387b349a3d8 actionlint

# The publisher of `cargo-audit` supplies no checksum for its program. Cargo verifies the source code.
RUN cargo install --locked --root /usr/local --version 0.23.0 cargo-audit \
  && rm -r /opt/cargo/registry \
  && chmod -R a+rwX /opt/cargo /opt/rustup

# The image contains this user with the number 1000.
USER ubuntu
WORKDIR /workspace
