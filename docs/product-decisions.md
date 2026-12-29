# Product decisions

The owner made these decisions on 2026-12-28. Only the owner can change them.
Session 2 uses them as the requirements for the architecture.

## Games

The first release supports two games:

- Minecraft Java Edition.
- Terraria, the Steam version for desktop computers.

The first release supports only the normal servers, without mods.
The owner also made these decisions on 2026-12-29:

- Offer all Minecraft versions with a server file, from 1.2.5. Correct the defect Log4Shell in the versions that have it.
- Offer the versions 1.2.5 to 1.6.4 without the examination of the accounts, because the old service of Mojang does not operate.
  The [reasons and the limits](adr/0006-game-servers-as-data.md#old-versions-of-minecraft) are in ADR 0006.

Support for Minecraft modpacks comes in the release after it. Modrinth and FTB are first, and the CurseForge server files are next.
For CurseForge, the default is a server file that the user downloads in the browser. As an option, the user can supply their own CurseForge key.
The facts are in [the research](research/server-files-and-modpacks.md).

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

The license is the GNU Affero General Public License, version 3 or later. The SPDX identifier is `AGPL-3.0-or-later`.
The copyright name is `SkaarlK`. The license text is in [`LICENSE`](../LICENSE).

- All persons can use, change, and redistribute the software.
- A person who distributes the software must supply its source code under the same license.
- A person who offers a changed version through a network must offer its source code to the users.
- The license does not permit closed-source versions.
- Private use without distribution has no obligations, with or without changes.
- The [private play exception](../LICENSE-EXCEPTION.md) permits free private play with friends without the network rule.
- The full license applies when a person asks for something in exchange for access.
- Before the owner accepts code from another person, that person must agree to the exception.
- Put the license and the exception in the package metadata when the code starts.
- Use only dependencies that have a license compatible with `AGPL-3.0-or-later`.
- Apply this rule to the comparison of GUI frameworks.
- Make `cargo-deny` stop the checks if a dependency has an incompatible license.

The statements of the owner about guarantees and security are in [`DISCLAIMER.md`](../DISCLAIMER.md).

## Items for Session 2

- Decide how the updater and `pacman` operate together. Two programs must not replace the same files.
- Read the [research](research/README.md) about the add-ons, the dependencies, and Windows.
- Confirm that headless use is feasible on each operating system.
