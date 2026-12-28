# Architecture decision records

An architecture decision record (ADR) gives one decision, its reasons, and its effects.
Each exception to the engineering standards in [`CLAUDE.md`](../../CLAUDE.md) also needs an ADR.

## Procedure

1. Copy [`template.md`](template.md) to `NNNN-short-title.md`. Use the next number, and start at `0001`.
2. Write the record. Set the status to "Proposed".
3. Ask the owner for approval in the pull request.
4. Set the status to "Accepted" after the owner approves.
5. Add the record to the list below.

Do not change the decision in an accepted record. Write a new record that replaces it.

## Records

| Record | Decision | Status |
|---|---|---|
| [0001](0001-process-model.md) | A daemon owns the servers. A helper gets administrator rights for one task only. | Accepted |
| [0002](0002-gui-framework.md) | The GUI uses `iced` with its software renderer | Accepted |
| [0003](0003-signed-updates.md) | Updates use TUF with the `tough` crate and the release keys | Accepted |
| [0004](0004-windows-installation.md) | One `.msi` does the installation, the update, and the rollback | Accepted |
| [0005](0005-arch-linux-packages.md) | On Arch Linux, only `pacman` replaces the program files | Accepted |
| [0006](0006-game-servers-as-data.md) | One data file describes each game | Accepted |
| [0007](0007-network-add-ons.md) | The add-ons are modules with a data record | Accepted |
| [0008](0008-configuration-layers.md) | TOML files in three layers | Accepted |
| [0009](0009-http-and-dns.md) | One HTTP client, with a small resolver for Quad9 | Accepted |
| [0010](0010-unsafe-code.md) | One crate for `unsafe` code, and separate programs with few rights | Accepted |
| [0011](0011-game-server-isolation.md) | Each game server operates in isolation from the first build: AppContainer on Windows, `bubblewrap` and Landlock on Linux | Accepted |
