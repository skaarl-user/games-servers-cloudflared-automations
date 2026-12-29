# 0003: Signed updates

- Status: Accepted by the owner on 2026-12-28
- Date: 2026-12-28

## Context

An attacker can control the network, a mirror, or the GitHub account. This attacker must not be able to install a changed update.

- Only the release keys on the YubiKeys of the owner can approve a release.
- `yubico-piv-tool` signs a maximum of 3071 bytes. See [the YubiKey procedure](../security/yubikey.md#size-limit).
- The design must prevent rollback, freeze, and mix-and-match attacks. It must support key rotation, revocation, and a lost key.
- We must not invent a cryptographic protocol.

## Options

| Option | Advantages | Disadvantages |
|---|---|---|
| The Update Framework (TUF) with the `tough` crate | A published standard for exactly these attacks. A maintained Rust client. | Three signatures for each release |
| One signed manifest with a version and an expiry date | One signature for each release | We must design rotation, revocation, and freeze protection. That is a new protocol. |
| GitHub attestations or Sigstore | No key for the owner | The proof depends on the GitHub account, which the attacker can control |

## Decision

Use TUF, specification 1.0.x [1], with the `tough` crate [2].

### Roles and keys

| Role | Release keys | Signatures necessary | Expiry | When the owner signs |
|---|---|---|---|---|
| Root | Key 2 (the spare YubiKey) | 1 | 730 days | When a key changes |
| Targets | Keys 1 and 2 | 1 | 400 days | Each release |
| Snapshot | Keys 1 and 2 | 1 | 400 days | Each release |
| Timestamp | Keys 1 and 2 | 1 | 90 days | Each release, and a minimum of one time in 90 days |

- Until the second YubiKey exists, key 1 has all roles. Then keys 1 and 2 sign a new root that moves the root role to key 2.
- Do this move before the first stable release.
- There is no online key. GitHub Actions cannot sign.

### Conditions and results

| Condition | Result |
|---|---|
| Key 1 is lost | Key 2 signs the releases. Key 2 also signs a new root without key 1. |
| Key 1 and its PIN are stolen | Key 2 signs a new root without key 1. The thief cannot remove key 2. |
| Key 2 is lost | Key 1 signs a release. The new program contains a new root with a new spare key. |
| Key 2 and its PIN are stolen | The thief can change all keys. Each user must install the software again. |
| The two keys are lost | Each user must install the software again |

### Location of the files

- The large files stay in the immutable GitHub release.
- The signed metadata is in a new branch with the name `updates`. The software reads it from `raw.githubusercontent.com`.
- An immutable release cannot contain the metadata, because the owner must renew the timestamp without a release.
- The branch does not need protection against changes. The signatures protect the contents.

### Contents

- The targets file contains the hash, size, version, and channel of the newest files of each channel.
- It also contains the hash of `releases.json`. This file has no size limit.
- `releases.json` lists each release, its status, its `.msi` hash, and the hash of each installed file.
- The status can be `withdrawn`. The software then tells the user to update.

### Rules for the updater

1. Start from the newest root that the software verified before. If the program contains a newer root, use that one.
2. Verify the metadata with `tough`, and enforce the expiry dates.
3. Select only a version that is higher than the installed version, and only from the selected channel.
4. Do not select a version that failed before on this computer.
5. Download the file with the size limit from the metadata. Verify the hash.
6. If a check fails, stop and tell the user. There is no bypass.

Rule 1 is necessary. `tough` stores the new root, but it does not use it at the next start.
Our test showed that an attacker could otherwise use a revoked key again.

### Checks at each time

| Time | Check |
|---|---|
| Before installation | Signatures, expiry, version, channel, size, and hash |
| During installation | The helper repeats all checks on a copy in a protected directory. See [ADR 0004](0004-windows-installation.md). |
| After installation | The hash of each installed file, and a self-test |
| At each start | The signatures of the stored metadata, and the hash of each program file. The expiry date is not a condition here. |

- The first start needs an internet connection, because the `.msi` cannot contain a signature of itself.
- If the metadata expires, the game servers continue. The software tells the user that it cannot confirm new updates.

### Signature procedure for the owner

1. The workflow makes the release files and the unsigned metadata. It attaches them to the draft release.
2. The script `scripts/sign-release.ps1` downloads the files and compares each hash with the metadata.
3. The script shows the version, the commit, and each change since the last release.
4. The owner signs three small files. Each signature needs the PIN and a touch.
5. The script verifies the signatures. The owner then publishes the release.
6. The script puts the metadata into the `updates` branch. The update is then available.

A signature for a root file needs a different command, so that the owner cannot sign one by mistake.

## Effects

- Our tests accepted and rejected all cases correctly. The largest file was 1,841 bytes, so the signing limit is sufficient.
- The owner must sign one small file each 90 days, also without a release.
- An attacker with the GitHub account can stop updates. The user gets an alert after a maximum of 90 days.
- The owner trusts the GitHub build. A changed build is a risk that the signature cannot remove. See [the threat model](../security/threat-model.md).
- `tough` had security defects in 2025 and 2026 [3]. Use version 0.24.1 or later, and monitor it with `cargo-audit`.
- `tough` uses `aws-lc-rs`, which contains C and assembly code. We use it also for TLS, so there is only one cryptographic library.
  On Windows, it uses [assembled files of its publisher](../setup/development.md#dependencies).
- The updater tests in `release.yml` cannot use the real key before the owner signs. They use a test build with a test root.
- The version check must make sure that the release program does not contain the test root.

## Sources

1. [TUF specification](https://theupdateframework.io/specification)
2. [`tough` crate](https://docs.rs/tough)
3. [AWS bulletin 2026-019](https://aws.amazon.com/security/security-bulletins/2026-019-aws/) and [AWS bulletin 2025-007](https://aws.amazon.com/security/security-bulletins/AWS-2025-007)
