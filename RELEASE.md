# Releasing MUTHUR

A release starts with a tag. The tag builds the packages and creates a **draft**
on GitHub. Nothing is public until you press **Publish** there.

| What happens | What it does |
|---|---|
| Push to `main` or a pull request | Tests only |
| "Release - Build and Publish" started by hand | Builds and checks the packages, to download from the run. No release |
| Tag `vX.Y.Z` pushed | The same, plus a draft release with notes and checksums |
| **Publish** pressed on the draft | The release is public |

## What a release contains

- `muthur-os-terminal_X.Y.Z_amd64.deb`: Debian 12+ and Ubuntu 22.04+. The
  desktop app, the `muthur` terminal commands, `kys`, `muthur-ui`, the login
  session and the offline notes.
- `muthur-os-terminal_X.Y.Z_amd64.AppImage`: the desktop app with its offline
  notes, for any Linux, without installing.
- `SHA256SUMS`: checksums of both.

Arch users build from source, with `./install.sh` or `packaging/arch/PKGBUILD`.
There are no Windows or macOS builds.

## 1. Prepare

```bash
npm run version:set 0.3.0
```

This changes the version in every file that carries it. Then:

- `CHANGELOG.md`: move the entries under `[Unreleased]` to
  `## [0.3.0] - not released yet`. The release notes are taken from there.
- `SECURITY.md`: name the supported version.

```bash
npm run version:check
npm run update:readme-stats
node scripts/release-notes.cjs 0.3.0
```

The last command prints the release notes. Open a pull request and merge it when
the checks pass.

## 2. Try the packages

Start the workflow by hand: Actions, "Release - Build and Publish", Run workflow.
Download the packages from the finished run and try them on a real computer:

- [ ] The window opens, with colours, sound and the globe
- [ ] Shells, splits, copy and paste work
- [ ] After a restart the tabs come back
- [ ] `muthur doctor` and `muthur wiki search water` work (`.deb`)
- [ ] Uninstalling and rebooting leads to the normal login

## 3. Release

Put the release date into the changelog heading (`## [0.3.0] - 2027-01-31`) and
merge that. A tag without a date is refused. Then:

```bash
git switch main
git pull
git tag -a v0.3.0 -m "MUTHUR 0.3.0"
git push origin v0.3.0
```

After about 15 minutes the draft is under
[Releases](https://github.com/krko2n/Muthur-os-terminal/releases). Read it, then
press **Publish**.

## If something is wrong

Before publishing: delete the draft on GitHub and the tag, fix the problem on
`main`, and tag again.

```bash
git push --delete origin v0.3.0
git tag -d v0.3.0
```

After publishing: do not replace the files of a public release. Fix the problem
and release the next patch version.

## Version numbers

`MAJOR.MINOR.PATCH`, as in [Semantic Versioning](https://semver.org/). New
features raise MINOR, fixes raise PATCH. A tag with a suffix, such as
`v0.3.0-beta.1`, becomes a pre-release.
