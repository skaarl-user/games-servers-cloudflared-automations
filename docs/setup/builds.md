# Builds and releases

The rules are in [`CLAUDE.md`](../../CLAUDE.md), sections "GitHub Actions", "Versions", and "Releases".
This page tells how the scripts and the workflows obey these rules.

## Version

The version is only in `[workspace.package]` in the root [`Cargo.toml`](../../Cargo.toml). Each crate uses `version.workspace = true`.

Before each published build, do these steps on `develop`:

1. Increase `MAJOR`, `MINOR`, or `PATCH`. An RC has the suffix `-rc`, and a stable version has no suffix.
2. Run `cargo check`. This writes the version into `Cargo.lock`.
3. In `CHANGELOG.md`, move the changes from "Unreleased" to a section with the new version.

## Version check

[`scripts/check-version.sh`](../../scripts/check-version.sh) is the first job of each workflow. It stops the workflow in these conditions:

- The version is not higher than all published versions, stable and RC. It compares only the three numbers.
- A tag or a release with this version exists. A draft release is also a release.
- An RC does not come from `develop`, or a stable version does not come from `main`.
- The format is incorrect, or a number is too large for Windows Installer (255.255.65535).
- The crates have different versions.
- The workflow files are not the same as on `main`. GitHub then refuses the draft release [2].
- GitHub does not answer. A failed request must not look like an empty list.

If a draft release is incorrect, delete the draft before you use its version again. Nobody received this version.
GitHub refuses the tag of an immutable release forever, also after its deletion [1].

After the build, [`packaging/windows/test-msi.ps1`](../../packaging/windows/test-msi.ps1) compares the version in the file name, the `.msi`, `gsm`, and the daemon.
The update manifest does not exist yet. Session 8 or 9 adds its version to this comparison.

## Workflows

| Job | `rc.yml` | `release.yml` | Contents |
|---|---|---|---|
| Version check | Yes | Yes | See above |
| Checks | No | Yes | The container build, `scripts/check.sh`, and one SBOM for each program |
| Isolation tests on Windows | Yes | Yes | The [isolation tests](isolation-tests.md) with Java 25, Java 8, and the servers of Minecraft and Terraria. Also the unit tests of `gsm-os` and `gsm-games`. |
| Installation tests on Windows | Yes | Yes | The [installation tests](installation-tests.md) with `winget` and with the installers of the publishers |
| Windows build | Yes | Yes | The `.msi`, its installation, and its removal. Then the test programs for the other jobs. `release.yml` also does all tests on Windows. |
| Server tests on Windows | Yes | Yes | The installation of the `.msi`. Then the commands of `gsm` use the real servers of Minecraft and Terraria ([`test-servers.ps1`](../../packaging/windows/test-servers.ps1)). |
| Draft release | Yes | Yes | A GitHub attestation, `SHA256SUMS`, and the draft |

- A failed job stops all subsequent jobs. The workflow then makes no draft release.
- The job "Version check" has write access, because GitHub shows draft releases only with this access. It does not write.
- Only the job "Windows build" compiles for Windows. The other jobs download its programs.
- The `.msi` always comes from a clean computer. The cache contains only downloaded source code, so a damaged cache cannot supply a compiled file.
- The job makes the test programs after the `.msi`. They use the same compiled dependencies, and they never go into a release.
- If a job failed for an external cause, run only the failed jobs again. They use the programs of the same run.
- Each action has a fixed commit, because a tag can change.

> [!WARNING]
> `release.yml` is not complete. Do not publish a stable release before Session 10.
> The tests of the update and the rollback do not exist yet.

### Tests that passed before

The isolation tests and the installation tests are slow. In `rc.yml`, the job "Version check" examines if they are necessary.
[`scripts/passed-before.sh`](../../scripts/passed-before.sh) skips a test only if all these conditions are true:

- The same job passed in an earlier run of `rc.yml` on `develop`, not more than 14 days ago.
- The crates of the test, `Cargo.toml`, `Cargo.lock`, the compiler version, the test scripts, and `rc.yml` are the same. Only the version of our software can be different.

The script asks GitHub for the result of the job. A skipped job does not count as a passed job. The summary of the run shows the address of the earlier run.
The `.msi` test and the server tests always run, because they examine the published file. `release.yml` always does all tests.

### Start a workflow

GitHub shows a workflow only after its file is on `main`.
If a pull request changes a workflow file, the owner must merge `develop` into `main` before the next RC.
Reason: only a token with the permission "Workflows" can make the draft release, and the workflow cannot get this permission.

- Claude starts `rc.yml` on the branch `develop`, only when the owner asks for a build.
- The owner starts `release.yml` on the branch `main`.

## Early test of the `.msi`

The early `.msi` contains the programs `gsm`, `gsmd`, and `gsm-launcher`. It has no GUI, no add-ons, and no updater.
The test shows if Smart App Control blocks our files. See the [research](../research/windows-trust.md#smart-app-control).
It also lets a person host the game servers from the [command line](../command-line.md).

### Steps for the owner

1. Tell Claude to build the RC. The workflow makes a draft release.
2. Download the `.msi` and `SHA256SUMS` from the draft into the fixed folder of the [YubiKey procedure](../security/yubikey.md#before-you-start).
3. Compare the result of `Get-FileHash` for the `.msi` with the line in `SHA256SUMS`.
4. Test the `.msi` in [Windows Sandbox](sandbox-test.md). If a result is `FAILED`, stop and tell Claude.
5. Sign `SHA256SUMS` with the release key. Use the commands in [step 4](../security/yubikey.md#step-4-test-the-release-signature).
6. Attach the signature to the draft with the name `SHA256SUMS.sig`.
7. Publish the draft as a pre-release.
8. Send the direct link of the `.msi` to the user.

### Steps for the user

1. Open **Windows Security**, **App & browser control**, **Smart App Control settings**.
2. Write down the state: **On**, **Evaluation**, or **Off**. Do not change it.
3. Open the link, and then open the downloaded file.
4. Windows can show the warning "Windows protected your PC". Select **More info**, then **Run anyway**.
5. Windows asks for approval. The publisher is "Unknown". Select **Yes**.
6. Open **gsm early test** in the start menu.
7. Tell the owner the state from step 2, and what you saw in each step.

**Correct result:** a window shows `gsm`, the version, and the list of the commands.
You can type the commands of the [user guide](../command-line.md) into this window.

If Smart App Control blocks a file, it shows a message without the option "Run anyway". Stop then, and do not disable Smart App Control.

To remove the software, stop the servers with `gsm daemon stop`, and close the window. Then open **Settings**, **Apps**, **Installed apps**. Then remove **gsm (early test)**.

## Sources

1. [Immutable releases, GitHub](https://docs.github.com/en/code-security/concepts/supply-chain-security/immutable-releases)
2. [Create a release, GitHub](https://docs.github.com/en/rest/releases/releases#create-a-release)
