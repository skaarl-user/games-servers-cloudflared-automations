# 0002: GUI framework

- Status: Accepted by the owner on 2026-12-28
- Date: 2026-12-28

## Context

The owner has no preference, but security is the first criterion. See [product decisions](../product-decisions.md#gui-framework).
The GUI shows text that a stranger can control, such as a player name or a server log.

We compared `iced`, `egui`, and Slint. We did not compare Tauri.
Tauri uses a full web browser engine, and that is a much larger attack surface.

## Options

We made one small window with each framework. The method is in [the experiments](../research/architecture-experiments.md#gui-frameworks).

| Criterion | `iced` 0.14.0 | `egui` 0.38.1 | Slint 1.19.1 |
|---|---|---|---|
| License | MIT | MIT or Apache-2.0 | GPL-3.0-only, or two licenses that are not open source |
| Runtime crates, Windows | 90 | 96 | 179 |
| Runtime crates, Linux | 133 | 165 | 265 |
| `unsafe` in all runtime crates, Windows | 5,232 | 7,146 | 6,336 |
| `unsafe` in all runtime crates, Linux | 9,198 | 11,798 | 12,093 |
| `unsafe` in the crates of the framework | 5 | 77 | 604 |
| Loads the graphics driver | No | Yes (OpenGL) | No |
| Memory of the test window, Linux | 15 MB | 117 MB | 17 MB |
| Releases in the last 12 months | 0 | 11 | 10 |
| Stable interface | No. It calls itself "experimental" [1]. | No | Yes, 1.x |
| Screen readers | No | Yes | Yes |

The `unsafe` numbers do not include the crates that only declare operating system functions.
The number shows the quantity of code to trust. It does not show defects.

## Decision

Use `iced` with its software renderer (`tiny-skia`).

- It has the smallest number of crates and the smallest quantity of `unsafe` code.
- It does not load a graphics driver into our process.
- Its structure is a state, a pure update function, and a pure view function. This agrees with our architecture rules.
- Its MIT license is compatible with `AGPL-3.0-or-later`.

Slint is the reserve. Its GPL-3.0-only license is compatible with version 3 of the AGPL.
The combined program could then use only version 3, and not a later version.

## Effects

- `iced` had no main release for 12 months. Only its crate `iced_winit` had a correction in September 2026.
- If a security defect in `iced` has no correction after 30 days, change to Slint.
- This change affects only `gsm-gui`, because the GUI contains no product logic.
- A person who needs a screen reader must use the command-line interface.
- An update of `iced` can change its interface. Pin the version, and update it in a separate thread.

## Sources

1. [`iced` README](https://github.com/iced-rs/iced)
2. [Slint FAQ about licenses](https://raw.githubusercontent.com/slint-ui/slint/HEAD/FAQ.md)
3. Section 13 of the GNU GPL, version 3, permits a combination with the GNU AGPL, version 3.
