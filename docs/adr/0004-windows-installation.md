# 0004: Installation, update, and rollback on Windows

- Status: Accepted by the owner on 2026-12-28
- Date: 2026-12-28

## Context

- The user installs the software from a direct link to an `.msi` file.
- The update must use a protected directory, replace the files safely, and restore the last good version after a failure.
- The user selects the add-ons during installation.
- Windows Installer compares only three numbers of a version [1].

## Options

| Option | Advantages | Disadvantages |
|---|---|---|
| Install into the user profile | No administrator rights | Each program of the user can change our files |
| Install into `Program Files`, and use the `.msi` for updates | Files are protected. One mechanism for installation and update. | Windows asks for approval for each update |
| Install into `Program Files`, and replace the files ourselves | Fast updates | A second mechanism that we must design and test |

For the tool, we compared `cargo-wix` and WiX Toolset 7. The last release of `cargo-wix` was in March 2025.

## Decision

Install into `Program Files`, and use the same `.msi` for installation and update. Make it with WiX Toolset 7.

### Installer

- The installer shows the license and the list of add-ons. Only Cloudflared is selected.
- The installer writes the selection into `%ProgramData%\<product>\config\addons.d\10-installer.conf`.
- It does not download dependencies. The software does this at the first start, after the user selects a method.
- It contains no custom program that runs with administrator rights.
- It gives write access to `%ProgramData%\<product>` only to administrators and the system.
- When the user removes the software, the worlds and the user settings stay. The software tells the user where they are.

### Update by the helper

1. The daemon downloads the new `.msi` and the `.msi` of the installed version.
2. The software asks the user to stop all game servers. It does not stop them without permission.
3. The helper starts, and Windows asks for approval.
4. The helper copies the files into `%ProgramData%\<product>\staging`. It verifies each copy as [ADR 0003](0003-signed-updates.md) specifies.
5. The helper starts `msiexec` for the new version.
6. The helper compares each installed file with `releases.json`. Then it starts `gsmd self-test`.
7. If a step fails, the helper installs the `.msi` of the last good version. Then it does step 6 again.
8. The software shows the result. It does not try the failed version again.

The self-test does not read user data or use the network.
If the new version cannot use the data of the user, the software offers "Restore the last good version".

The installer must permit a lower version, because step 7 needs it. Only the helper uses this function, and only for the last good version.

## Effects

- One mechanism does the installation, the update, and the restoration. We test it in `release.yml`.
- Nobody confirmed that Windows Installer restores the old version when a new installation fails. The test must show this.
- Smart App Control can block the `.msi`, the programs, and the helper. See [Windows trust](../research/windows-trust.md).
- Test this early with a small `.msi`. See [the implementation plan](../architecture/implementation-plan.md).
- WiX Toolset 7 has a fee agreement. A user with less than 10,000 USD of revenue each year does not pay [2]. The owner accepted this agreement on 2026-12-28.
- If the project earns money later, examine this agreement again.
- Apply an Authenticode signature later between the build and the metadata. The design does not change.

## Sources

1. [Major upgrades, Microsoft](https://learn.microsoft.com/en-gb/windows/win32/msi/major-upgrades)
2. [License of WiX Toolset 7](https://feed.nuget.org/packages/WixToolset.Versioning/7.0.0/License)
