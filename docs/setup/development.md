# Development container and checks

The development container builds, tests, and runs the core and the command-line interface.
The definition is in [`Containerfile`](../../Containerfile). It contains all the tools of the checks.
It operates with rootless Podman and with Docker.

A Linux container cannot test the Windows installer. The workflows do this. See [builds](builds.md).

## Make the container

Run this command in the directory of the repository. With Docker, write `docker` in place of `podman`.

```sh
podman build --file Containerfile --tag gsm-dev .
```

Make the container again when `Containerfile` or `rust-toolchain.toml` changes.

## Use the container

With rootless Podman:

```sh
podman run --rm --interactive --tty --userns=keep-id:uid=1000,gid=1000 \
  --security-opt seccomp=unconfined --security-opt unmask=ALL --volume "$PWD:/workspace" gsm-dev
```

With Docker:

```sh
docker run --rm --interactive --tty --user "$(id -u):$(id -g)" \
  --security-opt seccomp=unconfined --security-opt systempaths=unconfined --security-opt apparmor=unconfined \
  --volume "$PWD:/workspace" gsm-dev
```

The options `--security-opt` let `bubblewrap` make the isolation of a game server in the container.
They decrease the separation of the container from your computer. Thus, use them only for this container, and run only our code in it.
Without them, the isolation tests fail, because the software then does not start a game server.
On Ubuntu 24.04, the computer must also permit user namespaces: `sudo sysctl kernel.apparmor_restrict_unprivileged_userns=0`.

These commands operate in the container:

| Command | Result |
|---|---|
| `cargo run --package gsm-cli -- --version` | Builds and starts `gsm` |
| `cargo build --workspace && cargo test --workspace` | Does all tests. The test of `gsm-cli` starts the daemon and the launcher, so build them first. |
| `scripts/check.sh` | Does all checks |
| `scripts/check.sh lint test` | Does only the named checks |

## Checks

[`scripts/check.sh`](../../scripts/check.sh) is the only location of the checks. `release.yml` uses the same script.

| Name | What it examines |
|---|---|
| `format` | The format of the code (`rustfmt`) |
| `lint` | The code for Linux and for Windows (Clippy). Each warning is an error. |
| `unsafe` | Each crate other than `gsm-os` forbids `unsafe` code ([ADR 0010](../adr/0010-unsafe-code.md)) |
| `test` | All tests on Linux, with the [isolation tests](isolation-tests.md) |
| `docs` | The documentation in the code |
| `dependencies` | Licenses, sources, and forbidden crates (`cargo-deny`) |
| `advisories` | Known defects of the dependencies (`cargo-audit`) |
| `scripts` | The scripts, the workflows, and the tests of the scripts |

- If one check fails, the script continues with the other checks. At the end, it lists the failures.
- A missing tool is a failure. The script does not skip a check silently.
- `lint` compiles the Windows code for `x86_64-pc-windows-gnu`. The releases use `x86_64-pc-windows-msvc`.

## Dependencies

The root [`Cargo.toml`](../../Cargo.toml) lists all planned dependencies in `[workspace.dependencies]`.
A crate uses a dependency with `workspace = true`. A new dependency needs the owner's review.

On 2026-12-28, we examined all the planned dependencies together, before a crate used them:

- They compiled for Linux and for Windows (`x86_64-pc-windows-gnu`) in the container.
- `cargo-deny` accepted all licenses, sources, and versions.
- `cargo-audit` found no known vulnerability. It gave one warning: nobody maintains `ttf-parser`, which `iced` uses.

`aws-lc-rs` has the feature `prebuilt-nasm`. Its assembly code for Windows needs the program NASM, or files that its publisher already assembled.
The Windows computers of GitHub do not list NASM. Thus, the build uses these files. The publisher verifies in its own tests that they agree with the source.

`igd-next` is without its default features. They add a second HTTP client, and [ADR 0009](../adr/0009-http-and-dns.md) permits only one.
