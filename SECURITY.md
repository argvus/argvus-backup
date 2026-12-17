<!--

  Replace the repository and package values below when creating a project from
  this packaging template.

-->

# Security Policy

## Supported Versions

Only the latest tagged release is actively supported.

| Version | Supported |
| ------- | --------- |
| latest tag | Yes |
| older releases | No |

## Reporting a Vulnerability

Please **do not** open a public issue for security vulnerabilities. Report
them privately so they can be addressed before disclosure:

- GitHub Security Advisories (preferred): `https://github.com/argvus/argvus-backup/security/advisories/new`
- Otherwise, contact the maintainers directly.

Please include:

1. Affected version/tag and package name (`argvus-backup`)
2. Steps to reproduce (commands, inputs)
3. Impact (what a malicious actor could do)
4. Suggested fix, if you have one

We aim to acknowledge reports within 5 business days and to triage a fix
within a reasonable window depending on severity.

## Verifying published packages

Packages are not distributed through GitHub Releases: no GitHub Release carries a package or a `SHA256SUMS` file. Packages are published to the OrbitBits pacman repository (`https://packages.orbitbits.com/arch/$arch`), which signs them with the OrbitBits package signing key, fingerprint `DE28149E82A46E5182C42E716FC4906130203368`. The public key is served at `https://packages.orbitbits.com/keys/`; compare its fingerprint with the value above. The OrbitBits pacman repository is not live yet, so the package is not available anywhere else for now. The former `argvus/packages` repository is no longer updated.

## Scope

This project produces an Arch Linux package (`.pkg.tar.zst`) built from this
repository. Security-sensitive behavior includes: the `sha256sums` validation
(no `SKIP`), the OrbitBits signing of repository packages (done in `orbitbits/packaging`), and the
source archive URL used by the CI PKGBUILD (`packaging/archlinux/pkgbuilds/remote/PKGBUILD`).

If you are reporting an issue in software this package ships, report it to the
upstream project and link it here.
