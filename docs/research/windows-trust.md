# Windows trust and protection functions

Date: 2026-12-28. This document is research, not a decision.
The decision of the owner about an Authenticode certificate is in [`yubikey.md`](../security/yubikey.md#release-signatures-and-authenticode).

## Two different signatures

| Signature | Who examines it | What it proves |
|---|---|---|
| YubiKey release signature | Our software, before an update | The owner approved these files |
| Authenticode signature | Windows | A certificate authority confirmed the publisher name |

One signature does not replace the other. Windows does not know the YubiKey release signature.
An Authenticode signature changes the file and its hash. Thus, apply it before you make and sign the manifest.

## Smart App Control

Smart App Control is a function of Windows 11 that blocks programs without trust.

- It asks a Microsoft cloud service about the program. If the service is not sure, it examines the signature [1].
- It blocks an unsigned program that the service does not trust [1].
- The user cannot make an exception for one program [1].
- It examines all code, and this includes `.dll` and `.msi` files [2].
- It blocks downloaded scripts such as `.ps1` files [2]. This can also block our release signing script.
- From Windows 11 version 25H2, the user can turn Smart App Control on again after turning it off [2].

Our `.msi` can thus be blocked, although its YubiKey signature is valid. Nobody tested this.

## SmartScreen

- A new file can cause a warning, also when it has a valid signature [3].
- The reputation increases with the number of downloads. There is no exact limit [3].
- Unsigned files start without reputation after each update [3].
- An Extended Validation (EV) certificate gives no advantage for SmartScreen [3].

## Administrator protection

- This function is available in all Windows 11 editions, and it is off by default. The security baselines of October 2026 turn it on [4].
- Windows asks for approval for each task with administrator rights. There is no automatic approval [4].
- The elevated program uses a different, hidden user profile. It cannot find the settings of the user [4].

## Windows firewall

- When a program listens on the network without a rule, Windows shows a question. An administrator can permit the program [5].
- For a user without administrator rights, Windows makes a block rule for each answer [5].
- A company can configure Windows to ignore local firewall rules. The option is `LocalPolicyMerge` [5].

## Items for Session 2

- Design the installation for users who have Smart App Control on. Do not tell them to disable it.
- Make the installer, the updater, and the privileged component operate with the Windows function "Administrator protection".
- Find if a Windows policy ignores the local firewall rules. Tell the user, and do not weaken the policy.
- Test an unsigned `.msi` with Smart App Control.

## Sources

1. [Smart App Control questions](https://support.microsoft.com/windows/smart-app-control-faq-285ea03d-fa88-4d56-882e-6698afdb7003)
2. [Smart App Control, text/plain](https://textslashplain.com/2026/04/28/smart-app-control/). This is not vendor documentation.
3. [SmartScreen reputation](https://learn.microsoft.com/windows/apps/package-and-deploy/smartscreen-reputation)
4. [Administrator protection, Microsoft](https://learn.microsoft.com/en-us/windows/security/application-security/application-control/administrator-protection)
5. [Windows firewall rules, Microsoft](https://learn.microsoft.com/windows/security/operating-system-security/network-security/windows-firewall/rules)
