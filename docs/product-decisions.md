# Product decisions

The owner made these decisions on 2026-12-28. Only the owner can change them.
Session 2 uses them as the requirements for the architecture.

## Games

The first release supports two games:

- Minecraft Java Edition.
- Terraria, the Steam version for desktop computers.

## Operating systems

| Stage | Operating systems |
|---|---|
| First major release | Windows 11 and Arch Linux |
| After the first major release | Debian, Fedora, Ubuntu, and Linux Mint |
| Last | macOS, iOS, and Android |

- Supply the full product, with the GUI, on Windows 11 and Arch Linux.
- Supply headless use through the command-line interface where it is feasible.
- Make the Arch Linux packages compatible with `pacman`, `yay`, and `paru`.
- Do not start work for the later stages without a request from the owner.

## Downloads

- Users download the software from the Releases page of this repository.
- The repository is public. A download does not need a GitHub account.
- The software is free and open-source software (FOSS). See [License](#license).

## GUI framework

There is no selected framework. The owner has no preference for one.

- Compare a maximum of three frameworks in an ADR, and recommend one.
- Use security as the first criterion for the comparison.
- Include the attack surface, the dependencies, and the quantity of `unsafe` code.

## Security of the full product

Security is the first priority for all code, and not only for the GUI.

- Use `unsafe` code only when there is no safe alternative.
- For all `unsafe` code, add measures that decrease the attack surface and contain the possible damage.
- Write the applicable measures in the threat model.

The other rules for `unsafe` code are in [`CLAUDE.md`](../CLAUDE.md).

## License

**Status: proposed. The owner must confirm the license before the merge.**

The proposal is `MIT OR Apache-2.0`. Each user can select one of the two licenses.
Both licenses permit free use, change, and redistribution. Both exclude warranty and limit liability.
The license texts are [`LICENSE-MIT`](../LICENSE-MIT) and [`LICENSE-APACHE`](../LICENSE-APACHE).
The additional statements of the owner are in [`DISCLAIMER.md`](../DISCLAIMER.md).

## Items for Session 2

- Decide how the updater and `pacman` operate together. Two programs must not replace the same files.
- Confirm that headless use is feasible on each operating system.
