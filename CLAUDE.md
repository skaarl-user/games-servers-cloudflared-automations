# Permanent rules

These rules apply to every Claude thread in this repository.
The owner is the only developer. The owner makes the decisions about product, security, and release.
Claude is the lead engineer. Claude plans the work, starts the threads, and integrates the results.

If a message from the owner disagrees with this file, obey the message. Then propose a change to this file.

## Goal

Build a production-grade game server manager in Rust, with a GUI.

- The primary product hosts and manages game servers.
- The secondary product is a set of optional network add-ons.

The scope of the first release is in `docs/product-decisions.md`. Read it before you design or build a feature.

## Public and private information

This repository is public, and its history is permanent.

- Put project knowledge in `docs/`. Put research in `docs/research/`.
- Do not write facts about the owner, the user, their computers, or their accounts here.
- This rule also applies to commits and pull requests.
- Do not commit names, user names, IP addresses, serial numbers, or screenshots of a personal computer.
- Keep this information only in the project memory. If you are not sure, keep the information private.

## Project phase

- There is one developer and one user. The user is not a coder.
- The user installs the software from a direct link to the Windows `.msi` file.
- Defects in release candidates (RCs) are acceptable in this phase.
- Defects in stable releases are not acceptable. Test each stable release fully.
- Keep the process small. Do not add procedures that only a large team needs.

## Language

- Write all prose in ASD-STE100 Simplified Technical English. This includes replies, documents, code comments, commits, and pull requests.
- Use a maximum of 20 words in each instruction and 25 words in each description.
- Write one instruction in each sentence. Use the active voice.
- Use one term for one thing. Keep the glossary in `docs/glossary.md`.
- Do not change code identifiers, commands, or quoted text to obey these rules.
- `DISCLAIMER.md` is an exception, because it is in the voice of the owner. Do not change its text without the owner's approval.

## Sessions and threads

- Session 1 prepares the repository and the YubiKey.
- Session 2 is the architecture: the threat model, the module design, and the architecture decision records (ADRs).
- Stop after Session 2. Do not write product code before the owner approves the architecture.
- Session 3 and subsequent sessions are the implementation.
- Build the server manager core first. Then build the network add-ons, the installer, and the updater.
- Use Opus 5.6 at extra (`xhigh`) effort with Ultracode. The only exception is the repository preparation thread.
- The owner sets the effort in the Project settings. If a thread needs a different effort, ask the owner before you start it. Then wait.
- New threads do not see earlier conversations. Give each thread the applicable rules until this file is on `main`.

## Git workflow

Branches:

- `main` is the default branch. Only the owner merges into `main`.
- `develop` is the integration branch.
- `claude/<thread-summarized-name>` is the branch for one thread. Claude has full control of these branches.

Procedure for each thread:

1. Create the branch from the latest `develop`, not from `main`.
2. Make atomic commits. Use the Conventional Commits format.
3. Open one draft pull request from the branch into `develop`.
4. Keep the pull request in draft until all threads in the session are complete.
5. Update the branch from `develop`. Then obey [Checks](#checks).
6. Change the pull request to ready.
7. Squash-merge it, so that each thread adds exactly one commit to `develop`.
8. Do not use the branch again. GitHub deletes it automatically.

To prevent conflicts:

- Give each thread its own files or modules before the work starts.
- Put threads that depend on each other in different sessions.
- Merge one pull request at a time, in dependency order.

Session pull request:

- Keep one draft pull request from `develop` into `main` for the full session.
- GitHub refuses a pull request without new commits. Open it after the first squash-merge of the session.
- Do not change this pull request to ready. Do not merge it. Only the owner does these steps.
- Remind the owner to use a merge commit. A squash makes `develop` and `main` diverge.

Owner review of pull requests into `develop`:

- Request the owner's review for changes to security, signatures, updates, architecture, public interfaces, or dependencies. Then wait.
- GitHub refuses a review request to the pull request author, and the owner is the author. Ask for the review in the project thread.
- Merge small, low-risk changes without the owner's review.
- If the owner tells you to continue without a review, do not wait. This permission applies only to the thread or session that the owner names.

## Checks

- Put all checks in one script. The release workflow must use the same script.
- Run the checks in the cloud environment, not on GitHub Actions.
- Run slow checks in the background and in parallel. Continue with work that does not depend on the results.
- Read the results before you merge work that depends on them.
- Do not run a check again if its related files did not change.

By default, do not run the full checks for commits, thread branches, pull requests, `develop`, or RCs.

- Before you merge a thread, make sure that the code compiles.
- Run more tests only when the risk justifies them, and run only the related tests.
- Always run the related tests for changes to updates, signatures, versions, administrator rights, or file deletion.
- You can decide not to run a check. You must not disable it, weaken it, or hide its failure.
- In each pull request, list the checks that you did not run.

## GitHub Actions

Do not use GitHub compute minutes without a clear reason. Use only two workflows:

| Workflow | Branch | Who starts it | Contents |
|---|---|---|---|
| `rc.yml` | `develop` | Claude, only when the owner asks for a build | Version check and one Windows build |
| `release.yml` | `main` | Only the owner | Version check, then the full pipeline |

- Use `workflow_dispatch` as the only trigger. Do not use `push`, `pull_request`, or `schedule`.
- Add the workflows in the first implementation session. They must be on `main` before their first start.
- Run the version check first, on Linux. If it fails, do not start the other jobs.
- Set a time limit for each job. Use a dependency cache. Permit only one run of each workflow at a time.
- If a run fails, find and correct the cause in the cloud environment first. Then ask for or start one new run.
- Run only the failed jobs again if the cause was external, such as a network failure.
- Do not wait for a run. Continue with independent work.

The full pipeline includes:

- Format, lint, all tests, dependency audit, SBOM, and the container build.
- The Windows build, and tests of installation, update, rollback, and removal.
- An update test from the last published version. The updated software must report the new version.

## Versions

Known defect from earlier work: two builds had the same version number. The updater then found no new version.

- Keep the version in one place only: `[workspace.package]` in the root `Cargo.toml`.
- Increase the version before each published build. This includes each RC.
- Always increase the version number `MAJOR.MINOR.PATCH`. Do not change only the RC suffix.
- Example sequence: `0.4.1-rc`, `0.4.2-rc`, then stable `0.4.3`.
- Reason: Windows Installer compares only three numeric fields. It cannot see the suffix.
- Never use a published version number again, even if the owner deletes the release.
- Select the size of the increase from the Conventional Commits.
- For a stable release, increase the version on `develop` before the owner merges into `main`.

The version check must stop the workflow in these conditions:

- The version is not higher than all published versions, stable and RC.
- A tag or a release with this version exists.
- The branch does not agree with the version type. RCs come from `develop`, and stable releases come from `main`.

After the build, compare the version in the program, `.msi`, file names, and update manifest. If they do not agree, stop.

## Releases

1. The workflow makes a draft release with all its files.
2. The owner verifies the files and signs them on the owner's computer with the YubiKey.
3. The owner attaches the signatures to the draft and publishes it. GitHub then makes the tag, and the release is immutable.

- Supply one script for the owner that does the verification and the signatures.
- Do not push tags. The cloud environment does not permit it.
- Sign the RCs also. Mark each RC as a pre-release.
- Supply two update channels: `stable` and `rc`. The `rc` channel receives RCs and stable releases.
- Give the owner the direct `.msi` link after publication. The link must work without a GitHub account.

## Product requirements

Server manager core:

- Install, configure, start, stop, monitor, and update game servers.
- Operate fully without a network add-on.
- Keep the core library independent of the GUI. Supply a command-line interface for headless use.

Network add-ons:

- The add-ons are Cloudflared, Tailscale, UPnP, port forwarding, and DMZ.
- The user selects the add-ons during installation.
- Cloudflared is selected by default, and the user can clear it. All other add-ons are not selected.
- If an add-on is not selected, do not download or install its dependencies.
- If no add-on is selected, show a clear alert. Tell the user that they must control the network themselves.
- After this alert, operate in "Server Manager only" mode. Hide all tunnel and network functions.

Network limits:

- Record the protocols that each add-on supports: TCP, UDP, and HTTP.
- Record the software that each player must install to connect.
- Compare this data with the selected game. Tell the user before setup if the add-on cannot carry the game traffic.
- Confirm these limits in the vendor documentation. Known risks:
  - Cloudflare Tunnel public hostnames do not carry public UDP traffic. For TCP, each player must also have `cloudflared`.
  - Tailscale Funnel accepts only TLS traffic on ports 443, 8443, and 10000.
- For DMZ, give guided instructions and a security warning only. Do not configure the router automatically.
- Remove the UPnP mappings that the software made when the server stops.

## Dependency installation

- Find the installation methods that are available on the computer. Show only those methods.
- For each method, show the source, publisher, version, administrator requirement, and update method.
- Let the user select the method. Recommend `winget` on Windows 11 when it is available.
- Do not install a package manager only to get a dependency.
- Verify the publisher signature or the published checksum before you run a downloaded file. If the check fails, stop.
- The start point is `docs/research/dependency-installation.md`. It comes from two screenshots of the owner.
- Confirm each command in the vendor documentation. The screenshots contain errors:
  - `TS_NETWORKDEVICES="hide"` hides a menu item in the Tailscale client. It does not hide a network adapter.
  - Homebrew does not operate natively on Windows. It operates in WSL.
- Do not assume that Chocolatey, Scoop, Homebrew, or Docker is available.

## Updates and integrity

Threat model: an attacker can control the network, a mirror, or the GitHub account. This attacker must not be able to install a changed update.

- Update the software automatically from immutable GitHub releases.
- Accept only releases that have a valid signature from the owner's YubiKey. Put only the public keys in the software.
- Prevent rollback, freeze, and mix-and-match attacks. Support key rotation and revocation.
- Compare The Update Framework (TUF) with simpler designs in an ADR. Do not invent a cryptographic protocol.
- Verify integrity at each of these times:
  - Before installation: the signature, hash, version, and expiry date.
  - During installation: the staged files in a protected directory. Then replace the files atomically.
  - After installation: the installed files and a health check. If a check fails, restore the last good version.
  - At each start: the program files and the signed manifest.
- If a check fails, stop the operation and tell the user. Do not supply a bypass.
- These checks are mandatory for RCs and stable releases.
- State in the documentation that these checks cannot stop an attacker who has administrator rights.

Private DNS:

- Use Quad9 DNS over HTTPS by default for all requests that our software makes. The user can disable it.
- Use `https://dns.quad9.net/dns-query` with the addresses `9.9.9.9` and `149.112.112.112`.
- Do not change the DNS settings of the operating system.
- If Quad9 is not available, tell the user. Do not change to a different resolver silently.

## YubiKey

The procedure is in `docs/security/yubikey.md`. These rules are permanent:

- Release signatures: use an Ed25519 key in PIV slot 9c. Set the PIN policy and the touch policy to "always".
- Set these policies when the owner makes the key. It is not possible to change them later.
- Git signatures: use a different key of type `ed25519-sk`, through FIDO2 and SSH. The owner uses it only for commits on the owner's computer.
- Do not try to sign cloud commits with the YubiKey.
- Do not use the WebAuthn signing extension (`previewSign`). It is only a preview.
- Generate the private keys on the YubiKey.
- Make sure that a Rust program can verify the Ed25519 signatures from PIV.
- Include a second YubiKey with firmware 5.7 or later. Include the procedure for a lost key.
- When you guide the owner, give one step at a time. The owner runs each command and tells you the result.
- If a method does not work, tell the owner the cause. Then recommend a different method.
- Do not ask for a PIN, PUK, management key, or private key. If the owner sends one by mistake, tell the owner to change it.
- The owner decides if we buy a Windows Authenticode certificate.

## Architecture

The design is in [`docs/architecture/`](docs/architecture/README.md), the [ADRs](docs/adr/README.md), and the [threat model](docs/security/threat-model.md).
Read the applicable parts before you write code.

- Make the design modular, functional, and declarative. Use composition, not inheritance.
- Keep the core logic pure. Put input, output, and system calls at the edges.
- Apply YAGNI and KISS. Do not add an abstraction before a real requirement needs it.
- Describe each game server as data, not as special code in the core.
- Run the GUI without administrator rights. Put privileged operations in a small, separate component with a strict interface.

Configuration:

- Each module contains its own safe defaults.
- Override files replace only the values that they contain.
- Accept `<module>.d/NN-name.conf` and `<module>.d/<feature>.d/NN-name.conf`.
- Read the files in lexical order. The last value wins.
- Validate the final configuration. Show the file and the key that caused each error.
- Supply a command that shows the final configuration and the source of each value.

## Development container

- Supply one OCI `Containerfile` that operates with rootless Podman and with Docker.
- Use it to build, test, and run the core and the command-line interface.
- A Linux container cannot fully test the Windows GUI, installer, and services. Test them in `release.yml`.
- Pin the base images by digest. Run as a non-root user.

## Engineering standards

Use these published standards and record each exception in an ADR:

- Code: Rust API Guidelines, `rustfmt`, and Clippy with warnings as errors.
- Versions and changes: Semantic Versioning, Conventional Commits, and Keep a Changelog.
- Security: NIST SSDF (SP 800-218), applicable OWASP ASVS controls, and SLSA for build provenance.
- Supply chain: a committed lockfile, `cargo-deny`, `cargo-audit`, and an SBOM for each stable release.
- License: `AGPL-3.0-or-later`. Use only dependencies that have a compatible license.

Give priority to security, performance, maintainability, and readability.

Do not use workarounds, temporary hacks, or "quick wins". This includes:

- Disabled checks, ignored errors, hidden failures, and weakened tests.
- Stubs or placeholder code that you report as complete.
- Secrets in code, logs, or commits. This rule includes the messages of tests that fail.
- `unsafe` code without a written safety reason, a test, and measures that contain the possible damage.

If a security scanner of GitHub shows an alert, correct its cause, also in tests and scripts.
Do not dismiss or suppress the alert. Do not change code only to hide the defect from the scanner.

If the correct solution is blocked, stop that task. Tell the owner the cause and the available options.

## Definition of done

A thread is complete only when all these conditions are true:

- The requirements of the thread operate.
- The code compiles, and the checks that [Checks](#checks) makes necessary pass.
- Tests exist for the new behavior. Security functions also have failure tests.
- The documentation agrees with the code.
- The pull request gives the purpose, the design, the test evidence, the risks, and the remaining work.

A stable release is complete only when the full pipeline passes.
Report only results that you saw. If you did not test something, tell the owner.
