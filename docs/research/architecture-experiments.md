# Architecture experiments

Date: 2026-12-28. This document is research, not a decision.
We made small test programs to prove the facts in the [ADRs](../adr/README.md). They are not product code, and they are not in this repository.

All tests used Linux and Rust 1.100.1. No test used Windows.

## Signed updates

The test program used `tough` 0.24.1. OpenSSL made the test keys and raw Ed25519 signatures, the same format that `yubico-piv-tool` makes.
The metadata came from one flat directory, the same as a Git branch.

| Test | Expected | Result |
|---|---|---|
| Valid release from key 1 | Accept | Accepted |
| Newer release from key 2 | Accept | Accepted |
| Old valid metadata after newer metadata (rollback) | Reject | Rejected |
| Expired timestamp (freeze) | Reject | Rejected |
| Unknown key | Reject | Rejected |
| Changed `.msi` with the same size | Reject | Rejected |
| Old signed targets file in a new release (mix-and-match) | Reject | Rejected |
| Changed metadata | Reject | Rejected |
| New root: key 1 removed, key 3 added | Accept | Accepted |
| Release from the removed key 1 | Reject | Rejected |
| Key 1 tries to remove key 2 | Reject | Rejected |
| The root role moves from key 1 to key 2, with the two signatures | Accept | Accepted |
| The same move without the signature of key 2 | Reject | Rejected |
| Key 2 is lost, and a new program contains a new root | Accept | Accepted |

### The updater must start from its stored root

One test failed at first. An attacker hides the new root file, and signs a release with the removed key 1.
`tough` accepted this release, because the test program started from the old root each time.
The same test was correct when the program started from the newest root that `tough` stored.

### Size of the signed files

The limit of `yubico-piv-tool` is 3071 bytes. The test had ten files in two channels.

| Role | Largest size in bytes |
|---|---|
| Root | 1,137 |
| Targets | 1,841 |
| Snapshot | 229 |
| Timestamp | 230 |

## GUI frameworks

We made one window with a title, a text, and a button for each framework. The window operated on a virtual screen without a graphics card.

- `egui` used `eframe` with `glow`. `iced` used `tiny-skia`. Slint used its software renderer.
- `cargo tree` gave the list of runtime crates for each target. The list does not include procedural macros and build tools.
- A script counted the word `unsafe` in the `src` directory of each crate. It ignored comments and texts.
- The numbers in the ADR do not include crates that only declare system functions. Examples are `windows-sys`, `libc`, and `linux-raw-sys`.
- The numbers for one framework include only the crates that its project makes.

| Measurement, Linux | `iced` | `egui` | Slint |
|---|---|---|---|
| Time of the first release build | 61 s | 96 s | 131 s |
| Program size | 7.6 MB | 12.6 MB | 18.7 MB |
| Memory | 15 MB | 117 MB | 17 MB |

`egui` can also use `wgpu`. On Windows, this gives 119 crates and 7,717 uses of `unsafe`.

## Private DNS

The test program used `reqwest` 0.13.5 with our own resolver and `hickory-proto` 0.26.4. A local program replaced Quad9.

| Test | Result |
|---|---|
| A request to an unknown name | The query went to our resolver |
| A request to `localhost` | The query went to our resolver, and not to the operating system |
| The resolver does not answer | The request failed. There was no other query. |

We did not test the real Quad9 service or HTTP/2.

## Containment on Linux

A launcher without `unsafe` code used `landlock` 0.4.8. Then it started a Java program. The kernel was version 6.18.

| Action of the Java program | Result |
|---|---|
| Write in its own directory | Permitted |
| Open the game port | Permitted |
| Read a file in the home directory | Refused |
| Write in `/tmp` | Refused |
| Open a different port | Refused |

We did not test the real game servers or Arch Linux.

## Safe interfaces for Windows

We read the source code of two crates. We did not run them.

- `interprocess` 2.4.11 can set an access list on a pipe. It refuses remote clients by default, and it can detect an existing pipe.
- `win32job` 2.1.0 can limit the memory and stop all processes of a job.
