# Code signing policy

Pilune is not signed yet. It has applied for free code signing for open source projects. Signed releases will carry this notice:

> Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org)

Until then, compare the SHA-256 on the [release page](https://github.com/JunnDung/pilune/releases) with the file you downloaded:

```powershell
(Get-FileHash .\Pilune-Setup.exe).Hash
```

## What is signed

Only files built from this repository by its [release workflow](../.github/workflows/release.yml): `pilune.exe`, `pilune-clean.exe` and the installer `Pilune-Setup.exe`. Files made by other projects are never signed by Pilune.

## Who does what

- **Committer and reviewer:** [JunnDung](https://github.com/JunnDung). Changes from everyone else arrive as pull requests and are reviewed before they are merged.
- **Approver:** [JunnDung](https://github.com/JunnDung). Every release is approved by hand before it is signed.

## Privacy

Pilune has no telemetry and no account. [PRIVACY.md](../PRIVACY.md) lists every connection a feature can make and the service it goes to.

## Changes to your PC

The installer works for the current user without administrator rights. While Pilune runs, it hides the Windows taskbar and handles the shortcuts you leave to it. The taskbar comes back when Pilune closes. To remove Pilune, use Windows Settings → Apps.
