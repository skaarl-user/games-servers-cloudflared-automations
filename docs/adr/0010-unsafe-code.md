# 0010: `unsafe` code and the separation of programs

- Status: Accepted by the owner on 2026-12-28
- Date: 2026-12-28

## Context

- The owner requires measures that contain `unsafe` code.
- Windows functions, the GUI framework, and the cryptographic library need `unsafe` code.
- The isolation of game servers is a different decision. See [ADR 0011](0011-game-server-isolation.md).

## Options

| Option | Advantages | Disadvantages |
|---|---|---|
| `unsafe` code in each crate that needs it | Less structure | A reviewer must examine all crates |
| One crate for all `unsafe` code | One place to examine and to test | The other crates need an interface to it |

## Decision

### Rules for `unsafe` code

- Only the crate `gsm-os` can contain `unsafe` code. All other crates use `#![forbid(unsafe_code)]`.
- First, use a crate that supplies a safe interface: `interprocess`, `landlock`, `rustix`, and `std`.
  `win32job` is not sufficient, because it limits only the working set and not the memory of a job.
- Each `unsafe` block contains one call, a safety reason, and a test. Clippy enforces the reason.
- `gsm-os` gives only safe functions to the other crates. It accepts no pointer and no handle from them.
- Dependencies also contain `unsafe` code. Thus, a new dependency needs the review of the owner.

### Separation

| Program | It contains | If it has a defect |
|---|---|---|
| `gsm-gui` | The most `unsafe` code of others | It has no network code, no keys, and no administrator rights |
| `gsmd` | Network code | It has no administrator rights. The helper does not trust it. |
| `gsm-launcher` | The relay for the game traffic | It operates in the isolation of the game server, so it has no more rights than this server |
| `gsm-helper` | Administrator rights | It has no network code, and it stops after one task |

### Build

- Keep the overflow checks on in release builds.
- Use Control Flow Guard on Windows, and full RELRO and PIE on Linux.
- Build with `cargo auditable`, so that the program contains its list of dependencies.

## Effects

- A reviewer finds all our `unsafe` code in one crate.
- The isolation needs 40 Windows functions. Two more functions read the location of Steam from the registry, and the real path of a file. All our `unsafe` code is for Windows. The Linux code has none.
