# Releases

How a version of `mando` is made, what it holds, and what an installer
checks before it trusts one.

Marks: *run* means it happened on GitHub or on a computer; *written* means
it exists and has not happened yet.

## How a release is made

Three workflows in `.github/workflows/`:

| File | Runs | Does |
| --- | --- | --- |
| `test.yml` | on every pull request, and on `main` after every merge | unit tests on macOS, Linux and Windows; `shellcheck`; the PowerShell scripts and the page's script parse; on a pull request, the title is a Conventional Commit and the program is built for all five targets |
| `release.yml` | on `main` only | release-please, and the files of a release |
| `build.yml` | when one of the two calls it | builds and packs the five targets |

The release workflow can write to the repository and sign attestations,
so it never runs for a pull request.

1. **Every pull request** builds the program for the five targets below
   (`test.yml`), so that a release is never the first time it is built.
2. **Every push to `main`** runs [release-please](https://github.com/googleapis/release-please).
   It keeps one pull request open, "chore(main): release X.Y.Z", with the
   next version in `Cargo.toml` and `Cargo.lock` and the notes in
   `CHANGELOG.md`. Version and notes come from the commits: `fix` raises
   the last number, `feat` the middle one, and before 1.0 a breaking change
   also the middle one.
3. **Merging that pull request** is the release. release-please tags
   `vX.Y.Z` and makes the GitHub release with the notes; `release.yml` then
   builds the programs, writes `SHA256SUMS`, attests the files and adds
   them to the release.

Nobody tags or uploads by hand. To release, merge the release pull
request.

GitHub must be told once to let the workflow open that pull request:
Settings, Actions, General, "Allow GitHub Actions to create and approve
pull requests".

## What a release holds

| File | For |
| --- | --- |
| `mando-aarch64-apple-darwin.tar.gz` | macOS, Apple silicon |
| `mando-x86_64-apple-darwin.tar.gz` | macOS, Intel |
| `mando-x86_64-unknown-linux-gnu.tar.gz` | Linux, 64-bit PC |
| `mando-aarch64-unknown-linux-gnu.tar.gz` | Linux, 64-bit ARM (the Radxa and its like) |
| `mando-x86_64-pc-windows-gnu.zip` | Windows, 64-bit PC: built, **never run** |
| `SHA256SUMS` | the SHA-256 of each file above |

Each holds the program and the license. The Linux programs are built on
Ubuntu 22.04, so they need a C library of version 2.35 or newer (Debian
12, Ubuntu 22.04, and later).

## What the installers check

`install.sh` and `install.ps1` take the released program for the computer
they run on, and build from source only where there is none to download
(no release yet, a private repository, no network, another kind of
computer) or with `--from-source`. The source is the folder the
installer is in, and nothing else: piped into a shell (`curl ... | sh`)
it is in no folder, so with nothing to download it stops. It does not
build or install what happens to lie in the folder it was started in.

Once a file is downloaded, anything wrong with it stops the install. It
is never a reason to go on quietly another way.

1. **Transport.** HTTPS only, TLS 1.2 or newer, also where the address
   leads on.
2. **SHA-256.** The file's SHA-256 must be the one `SHA256SUMS` of the
   same release states. This catches a damaged or swapped file. It does
   **not** catch someone who can change the release, because the sums
   come from the same place as the file.
3. **Attestation.** That is what the attestation is for. GitHub signs a
   statement that the file was built by a workflow, and keeps it apart
   from the release. The installer runs

   ```
   gh attestation verify <file> --repo <owner>/mando \
       --signer-workflow <owner>/mando/.github/workflows/release.yml \
       --source-ref refs/heads/main --deny-self-hosted-runners
   ```

   so the file must come from *the release workflow*, run on *main*, on
   GitHub's own runners. Any workflow of any branch can attest a file;
   those conditions are what make the statement worth something.

| `--attestation` | What happens |
| --- | --- |
| `auto` (default) | checked where `gh` is installed and logged in; elsewhere the installer says it was not checked and goes on with the SHA-256 |
| `require` | no install without the check |
| `skip` | the SHA-256 alone |

With `auto`, a check that *fails* stops the install: only a check that
*cannot be made* is passed over. For an install where it matters, use
`--attestation require`.

A private repository has attestations only on some GitHub plans. The
workflow attests when the repository is public and leaves the step out
when it is private. Releases of a private repository cannot be downloaded
without a login either, so there the installers build from source.

Every action in the workflow is pinned to a commit, not to a tag, and each
job has only the permissions it uses.

## What was verified

- *Run*, on a Mac, in the installer sandbox with a stand-in `curl` and
  `gh` (no real release existed): the latest release and a chosen
  version are installed; a wrong SHA-256, a missing `SHA256SUMS`, a
  failed attestation, and `require` without `gh` each stop the install
  with nothing installed; no release leads to a build from source.
- *Run*, on a Mac, in the installer sandbox (2026-12-24): piped into a
  shell with no release to download, in a folder that held another
  `Cargo.toml` and a program named `mando`, `install.sh` stopped; that
  program was neither run nor installed. `./install.sh --from-source`
  installed as before.
- *Written*: `install.ps1` (never run, like the rest of Windows).
- *Run* on GitHub: the builds of the five targets, the tests on the
  three systems, and release 0.1.0 with its notes and files. The
  installer downloaded and checked that release on a Mac. Not run: the
  attestation, which 0.1.0 does not have (`docs/status.md`).
