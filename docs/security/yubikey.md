# YubiKey procedure

This document gives the procedure for the two signature keys of the owner.
It also gives the procedure for a second YubiKey and for a lost YubiKey.
We used each command in this document on a YubiKey, unless the text says "not tested".

## The two keys

| Key | Type and location | Purpose |
|---|---|---|
| Release key | Ed25519, PIV slot 9c | Signs the manifest of each release |
| Git key | `ed25519-sk`, FIDO2 | Signs the commits that the owner makes on the owner's computer |

- The YubiKey makes the two private keys. They cannot leave the YubiKey in a readable form.
- Each signature needs a PIN and a touch.
- Only the public keys go into the software and into this repository.
- Claude does not sign cloud commits with these keys.
- We do not use the WebAuthn signing extension (`previewSign`), because it is only a preview.

## Rules

- Never send a PIN, a PUK, a management key, or a private key to a person or to Claude.
- If you send one by mistake, change it immediately.
- Never commit the serial number of a YubiKey. An attestation certificate contains it.
- Touch the YubiKey only when you started a signature. The YubiKey has no screen, so it cannot show what you sign.
- Do not reset the PIV application of a YubiKey that contains a release key. A reset deletes the key.
- Do not write to PIV slot f9. It contains the factory certificate, and nobody can restore it.

## Tools

| Tool | Tested version | Purpose |
|---|---|---|
| `ykman` | 5.9.2 | Configures the YubiKey and makes the release key |
| `yubico-piv-tool` | 2.7.3 | Makes the release signatures |
| Git for Windows | 2.56.1.2 | Supplies `git`, `ssh-keygen` (OpenSSH 10.6p2), and `openssl` |
| Yubico Authenticator (telephone app) | Not recorded | Sets the PINs, the PUK, and the management key |

`ykman` 5.9.2 cannot sign a file. Thus, the procedure also uses `yubico-piv-tool`.

Install `yubico-piv-tool` with this command:

```powershell
winget install --id Yubico.PIVTool --exact --version 2.7.3 --architecture x64 --source winget
```

Make sure that the signature is `Valid` and that the signer is Yubico AB:

```powershell
Get-AuthenticodeSignature "$env:ProgramFiles\Yubico\Yubico PIV Tool\bin\yubico-piv-tool.exe" | Format-List Status, SignerCertificate
```

## Before you start

Use a YubiKey with firmware 5.7 or later. Earlier firmware does not support Ed25519 in PIV.

Use a PowerShell window without administrator rights, unless a step tells you differently.
An administrator window can use a different account, and then `$HOME` is a different folder.

Set the number of the YubiKey first in each new window:

```powershell
$n = 1   # Use 2 for the second YubiKey.
$signing = "$HOME\dev\signing"
$pivTool = "$env:ProgramFiles\Yubico\Yubico PIV Tool\bin\yubico-piv-tool.exe"
$openssl = "$env:ProgramFiles\Git\usr\bin\openssl.exe"
New-Item -ItemType Directory -Force $signing | Out-Null
Set-Location $signing
```

When a command asks for a PIN, run that command alone. If you paste more lines, they can go into the PIN prompt.

## Step 1: Set the codes

A YubiKey has separate codes for each application. This procedure uses three codes:

| Code | Purpose | Limit |
|---|---|---|
| PIV PIN | Permits a release signature | 3 incorrect tries, then the PUK is necessary |
| PIV PUK | Unblocks the PIV PIN | 3 incorrect tries |
| FIDO2 PIN | Permits a Git signature | 8 incorrect tries, then a FIDO2 reset is necessary |

1. Write the three new codes on paper.
2. Set each code in Yubico Authenticator. Read the code from the paper when you type it.
3. Change the management key to a random AES256 key that the PIN protects.
4. Keep the paper in a safe location, away from the YubiKey.
5. Make sure that no default code stays:

```powershell
ykman piv info
ykman fido info
```

**Correct result:** There is no warning about a default PIN, PUK, or management key.
The PIV output shows that the management key is AES256 and that the PIN protects it. The FIDO2 output shows that a PIN is set.

You can also use these commands as an alternative to Yubico Authenticator. We did not test them:

```powershell
ykman piv access change-pin
ykman piv access change-puk
ykman piv access change-management-key --algorithm AES256 --generate --protect
ykman fido access change-pin   # Use an administrator window.
```

### Stop the OTP text

After a touch, the Yubico OTP application can type text into the active window. This text can identify the YubiKey.
We do not use this application. Disable it for USB:

```powershell
ykman config usb --disable OTP
```

## Step 2: Make the release key

It is not possible to change the PIN policy and the touch policy after this step.

**Caution:** This command replaces a key that is already in slot 9c.

```powershell
ykman piv keys generate --algorithm ED25519 --pin-policy ALWAYS --touch-policy ALWAYS 9c "release-key-$n.pub.pem"
```

Examine the new key:

```powershell
ykman piv keys info 9c
```

**Correct result:** The algorithm is ED25519, the origin is GENERATED, and the two policies are ALWAYS.

## Step 3: Make sure that the YubiKey is genuine

The YubiKey makes an attestation certificate for the release key. A factory certificate in slot f9 signs it.
This certificate chain ends at the public root certificate of Yubico. It proves these facts:

- Yubico made the YubiKey.
- The YubiKey made the release key.
- The PIN policy and the touch policy are "always".

These commands are for firmware 5.7.4 or later. Earlier firmware uses a different root certificate [1].

```powershell
$dir = "$signing\attestation-$n"
New-Item -ItemType Directory -Force $dir | Out-Null
Set-Location $dir
$pki = 'https://developers.yubico.com/PKI'
Invoke-WebRequest -UseBasicParsing "$pki/yubico-ca-1.pem" -OutFile root.pem
Invoke-WebRequest -UseBasicParsing "$pki/yubico-intermediate.pem" -OutFile intermediates.pem
ykman piv keys attest 9c attestation.pem
ykman piv certificates export f9 device.pem

$root = '62:76:0C:6A:6E:F9:16:79:F4:54:C8:90:2B:80:FD:00:98:25:B3:F2:5D:A9:0F:1F:BA:CE:2E:C6:58:6C:D5:A8'
$fingerprint = (& $openssl x509 -in root.pem -noout -fingerprint -sha256).Split('=')[1]
"Correct root certificate: $($fingerprint -eq $root)"
& $openssl verify -CAfile root.pem -untrusted device.pem -untrusted intermediates.pem attestation.pem

$attested = (& $openssl x509 -in attestation.pem -noout -pubkey) -join ''
$release = (Get-Content "$signing\release-key-$n.pub.pem") -join ''
"Same public key: $($attested -eq $release)"

$cert = [Security.Cryptography.X509Certificates.X509Certificate2]::new("$dir\attestation.pem")
$policy = ($cert.Extensions | Where-Object { $_.Oid.Value -eq '1.3.6.1.4.1.41482.3.8' }).RawData
"Policy: $([BitConverter]::ToString($policy))"
Set-Location $signing
```

**Correct result:**

```text
Correct root certificate: True
attestation.pem: OK
Same public key: True
Policy: 03-02
```

In the policy, `03` is "PIN always" and `02` is "touch always" [1].
Do not publish the files in the `attestation-1` and `attestation-2` folders. They contain the serial number.

## Step 4: Test the release signature

Make a test file:

```powershell
[IO.File]::WriteAllText("$signing\signature-test.txt", "Release key $n test. This is not a release.`n")
```

Sign the file. Type the PIV PIN, and then touch the YubiKey:

```powershell
& $pivTool -a verify-pin --sign -s 9c -A ED25519 -i signature-test.txt -o signature-test.sig
```

The signature is a raw Ed25519 signature of 64 bytes. Verify it:

```powershell
& $openssl pkeyutl -verify -pubin -inkey "release-key-$n.pub.pem" -rawin -in signature-test.txt -sigfile signature-test.sig
```

Then make sure that a signature needs a touch. Run the signature command again with a different output file, and do not touch the YubiKey.

**Correct result:** The command fails with `Failed signing data: Authentication error.`

### Size limit

`yubico-piv-tool` 2.7.3 signs a maximum of 3071 bytes. We found this limit in its source code.
Thus, the owner signs a small manifest that contains the hashes of the release files. The owner does not sign the `.msi` directly.

### Verification in Rust

A Rust program can verify the signature with the `ed25519-dalek` crate. We tested version 2.2.0 with the `pem` and `pkcs8` features:

```rust
use ed25519_dalek::{pkcs8::DecodePublicKey, Signature, VerifyingKey};
use std::error::Error;

fn verify(pem: &str, message: &[u8], signature: &[u8]) -> Result<(), Box<dyn Error>> {
    let key = VerifyingKey::from_public_key_pem(pem)?;
    let signature = Signature::from_slice(signature)?;
    // `verify_strict` also rejects weak public keys.
    key.verify_strict(message, &signature)?;
    Ok(())
}
```

This code is a proof only. The architecture session selects the final design of the updater.

## Step 5: Make the Git key

The Git key needs two parts: a file on the computer, and the YubiKey.
The file contains the public key and an encrypted key handle. Only the YubiKey can decrypt the key handle [2].
A copy of the file is not sufficient for a signature.

```powershell
$env:PATH = "$env:ProgramFiles\Git\usr\bin;$env:PATH"
New-Item -ItemType Directory -Force "$HOME\.ssh" | Out-Null
ssh-keygen -t ed25519-sk -O verify-required -C "git-signing-key-$n" -f "$HOME\.ssh\git_signing_key_$n"
```

- The change of `PATH` applies only to this window. Without it, `ssh-keygen` cannot start its helper program.
- `verify-required` makes the FIDO2 PIN mandatory for each signature.
- `-C` prevents a default comment that contains the user name and the computer name.
- Do not add `-O resident`. Without it, a stolen YubiKey alone is not sufficient for a Git signature.
- A passphrase is optional. It protects only the file on the computer.

Do not install an SSH server. Git signatures do not need one.

## Step 6: Set up Git

These settings apply only to repositories in `$HOME\dev`. Other repositories keep their settings.
Use the private `noreply` email address of the GitHub account, because this repository is public.

```powershell
$dev = "$HOME\dev".Replace('\', '/')
$config = "$dev/.gitconfig"
$gitKey = "$HOME\.ssh\git_signing_key_$n.pub".Replace('\', '/')
$name = '<GitHub user name>'
$email = '<GitHub noreply address>'
git config --file $config user.name $name
git config --file $config user.email $email
git config --file $config user.signingkey $gitKey
git config --file $config gpg.format ssh
git config --file $config gpg.ssh.allowedSignersFile "$dev/signing/allowed_signers"
git config --file $config commit.gpgsign true
git config --file $config tag.gpgsign true
git config --global "includeIf.gitdir/i:$dev/.path" $config

$key = (Get-Content $gitKey).Split(' ')[0..1] -join ' '
[IO.File]::AppendAllText("$signing\allowed_signers", "$email namespaces=`"git`" $key`n")
```

`allowed_signers` contains one line for each Git key. Git uses this file to verify the signatures on this computer.

Make a signed commit in a repository in `$HOME\dev`:

1. Run `git commit`.
2. At the terminal prompt `Enter PIN for ED25519-SK key:`, press Enter. Do not type the PIN here.
3. Type the FIDO2 PIN in the Windows dialog.
4. Touch the YubiKey.
5. Verify the commit:

```powershell
git --no-pager log --show-signature -1
```

**Correct result:** `Good "git" signature for <GitHub noreply address> with ED25519-SK key ...`

On Windows, `ssh-keygen` does not use the text from the terminal prompt. We found this in its source code.

GitHub can show "Verified" for commits with a registered signing key.
We did not test this for an `ed25519-sk` key, and the GitHub documentation does not mention this key type.

## Second YubiKey

The second YubiKey is a spare. It must have its own release key and its own Git key.
It is not possible to copy a private key from one YubiKey to a different YubiKey.

1. Get a YubiKey 5 with firmware 5.7 or later. The normal version is sufficient, and a FIPS version is not necessary.
2. Do steps 1 to 6 with `$n = 2`. Use different codes.
3. Send only `release-key-2.pub.pem`, `git_signing_key_2.pub`, and the test signature to Claude.
4. Keep the second YubiKey in a different location from the first one.
5. Test the second YubiKey two times each year with step 4.

Do not buy the FIPS 140-2 version. Its firmware is 5.4, and it cannot make an Ed25519 key in PIV [8].

Do this procedure **before the first release**. The software can accept only the release keys that it already contains.

To make a Git signature with the second YubiKey, set `user.signingkey` to `git_signing_key_2.pub`.

Status: we did not do this procedure on a second YubiKey.

## Lost or stolen YubiKey

A person who finds the YubiKey also needs the PIN. After three incorrect tries, the PIV PIN is blocked.
Do this procedure immediately, although the PIN protects the key.

If a different person can know the PIN, tell Claude first. The replacement is then urgent.

### You have the second YubiKey

1. Do not publish a draft release until this procedure is complete.
2. Tell Claude the number of the lost release key. Do not send the serial number.
3. Claude prepares a release that removes the lost release key from the software.
4. Sign this release with the second YubiKey, and publish it.
5. In `allowed_signers`, add `valid-before="YYYYMMDD"` to the options of the lost Git key. Use the date of the loss.
6. If the lost Git key is registered on GitHub, remove it there.
7. Set `user.signingkey` to the Git key of the second YubiKey.
8. Get a new YubiKey, and do steps 1 to 6 with the subsequent number. Never use a key number again.
9. Claude adds the new release key in a subsequent release. Sign that release with the second YubiKey.

In step 5, a line in `allowed_signers` has this format. Earlier commits stay valid.
A thief can change the date of a commit, so this option is not full protection.

```text
<GitHub noreply address> namespaces="git",valid-before="20300131" sk-ssh-ed25519@openssh.com AAAA...
```

### You do not have a second YubiKey

The installed software cannot accept a new release, because nobody can make a valid signature.

1. Get a new YubiKey, and do steps 1 to 6 with the subsequent number.
2. Claude replaces the release key in the software.
3. Publish a new release that has a signature from the new release key.
4. Send the direct `.msi` link to each user through a channel that they trust. Each user must install the software again.

### If you find the YubiKey again

Do not use its keys again after the software removed its release key.
Reset the YubiKey, and do steps 1 to 6 with the subsequent number.

Status: we did not test the lost-key procedure. The software does not exist yet.

## Blocked codes

| Condition | Procedure |
|---|---|
| The PIV PIN is blocked | Run `ykman piv access unblock-pin`, and type the PUK. Not tested. |
| The PIV PIN and the PUK are blocked | The release key is lost. Do the lost-key procedure. You can use the same YubiKey again after a PIV reset. |
| The FIDO2 PIN is refused three times | Remove the YubiKey, and connect it again. Then read the PIN from the paper. |
| The FIDO2 PIN is blocked | The Git key is lost. Reset FIDO2, then do steps 1, 5, and 6 with the subsequent number. |

These commands delete all the keys of one application:

```powershell
ykman piv reset    # Deletes the release key.
ykman fido reset   # Deletes the Git key. Use an administrator window.
```

## Release signatures and Authenticode

These two signatures have different functions. One does not replace the other.

| Question | Release signature | Authenticode signature |
|---|---|---|
| Who makes it? | The owner, with the YubiKey | The owner or a signing service, with a certificate |
| Who verifies it? | Our software, before an update | Windows, before a program starts |
| What does it prove? | The owner approved these files | A certificate authority confirmed the publisher name |
| What does it prevent? | A changed update, also after an attack on the GitHub account | An "unknown publisher" warning. It can also prevent a block by Smart App Control. |
| What does it cost? | No cost after you buy the YubiKey | The price depends on the certificate authority |

- Windows does not know the release key. Thus, the release signature does not prevent a Windows warning.
- An Authenticode signature changes the file. Apply it before you make and sign the manifest.
- The first installation is a special case. Our software is not there yet, so only Windows examines the `.msi`.

Decision of the owner, 2026-12-28: start without a certificate. After the first release, apply to the free service of SignPath Foundation [9].

- Until then, Windows does not know the publisher of the `.msi`. Smart App Control can block it.
- With this service, Windows shows "SignPath Foundation" as the publisher.
- SignPath Foundation can refuse the application. The owner then makes a new decision.

These conditions of SignPath Foundation affect the design [9]:

- An automated build makes the files from the source code.
- The home page of the project contains a code signing policy.
- If the software sends user data to other systems, the installer tells the user. The user can disable this function.
- The software does not contain functions that find or use security defects.

More facts and sources are in [`windows-trust.md`](../research/windows-trust.md).

## Requirements for the updater

These items are input for the architecture session:

- Accept a minimum of two release keys, so that the second YubiKey can replace the first one.
- Permit a signed release to add a release key and to remove a release key.
- Decide how the software prevents an attack with a stolen release key. The attacker could try to remove the good key.
- Keep a place for the Authenticode signature between the build and the manifest.
- Keep the signed manifest at 3071 bytes or less, or sign a hash of a larger file.
- Test the verification with the test signature in this document.

## Public keys and test signature

Release key 1:

```text
-----BEGIN PUBLIC KEY-----
MCowBQYDK2VwAyEA3Lu2zwDzVZNxjUA+Fc2kRQR/1KOXPErvAbTM7QAVMOQ=
-----END PUBLIC KEY-----
```

Git key 1:

```text
sk-ssh-ed25519@openssh.com AAAAGnNrLXNzaC1lZDI1NTE5QG9wZW5zc2guY29tAAAAIPnyGBUYnO5CLz29NDE0UCFYi+jje3TdGpEwOsxzNjvUAAAABHNzaDo= git-signing-key-1
```

Test signature of release key 1. The message is one line, and it ends with one line feed (LF):

| Item | Value |
|---|---|
| Message | `Release key 1 test. This is not a release.` |
| Signature, Base64 | `FRQktF9rkvMnz/+MuOKH1m53eYCmBKcDlyZTqBTOPc/91KBkQreFQYXqzvYIucw2cTEvEKvk9GVnOTTwGv+nCA==` |

## Test results

Date: 2026-12-28. We saw these results with one YubiKey 5 that has firmware 5.8.0.

| Test | Result |
|---|---|
| Release key 1: algorithm, origin, and policies | ED25519, GENERATED, PIN ALWAYS, touch ALWAYS |
| Attestation of release key 1 | Valid to "Yubico Attestation Root 1", with the same public key and policies |
| Verify the test signature in Rust and OpenSSL | Accepted by each program |
| Verify a changed message | Rejected |
| Verify with a different public key | Rejected |
| Make a release signature without a touch | Failed as expected |
| Verify a commit with the Git key, on two computers | Accepted. The signature data records the PIN and the touch. |
| Verify a changed commit message | Rejected |

We did not test these items:

- The procedure with a second YubiKey, and the lost-key procedure.
- The "Verified" label on GitHub for an `ed25519-sk` key.
- The `ykman` commands that set the codes, and the command that unblocks the PIV PIN.
- The `openssl pkeyutl` command on Windows. We used it on Linux.
- The commands with the `$n`, `$signing`, and `$HOME` variables. On Windows, we used the same commands with fixed names and paths.

## Sources

1. [PIV attestation, Yubico](https://developers.yubico.com/PIV/Introduction/PIV_attestation.html)
2. [Key generation, Yubico](https://developers.yubico.com/U2F/Protocol_details/Key_generation.html)
3. [PIV commands of `ykman`, Yubico](https://docs.yubico.com/software/yubikey/tools/ykman/PIV_Commands.html)
4. [YubiKey 5 applications, Yubico](https://docs.yubico.com/hardware/yubikey/yk-tech-manual/yk5-apps.html)
5. [`yubico-piv-tool` source code](https://github.com/Yubico/yubico-piv-tool)
6. [`ssh-keygen` manual, OpenSSH](https://man.openbsd.org/ssh-keygen.1)
7. [About commit signature verification, GitHub](https://docs.github.com/en/authentication/managing-commit-signature-verification/about-commit-signature-verification)
8. [FIPS versions, Yubico](https://docs.yubico.com/hardware/yubikey/yk-tech-manual/yk5-fips-140-compare.html)
9. [Terms for open-source projects, SignPath Foundation](https://signpath.org/terms)
