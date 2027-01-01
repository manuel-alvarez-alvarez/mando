# mando: guide for agents

`mando` (Spanish for "remote control") drives a monitor from a computer:
which input is on which part of the screen, which computer has the keyboard
(the monitor's KVM), and every other setting the monitor exposes. It is one
Rust program with a command line and a local web page. It talks to the
monitor over DDC/CI, the control channel inside the video cable.

One monitor is supported today, the Philips Evnia 49M2C8900. The code is
built so that another monitor is one folder and one line: see
`docs/adding-a-monitor.md`.

## Rules that are not negotiable

1. **Never send the monitor a command you guessed.** A vendor command goes
   into a table only if (a) the monitor lists the code in its own capability
   string and the maker's own program names it, or (b) it was run on that
   exact monitor with the owner present. The same channel carries firmware
   and service commands; a wrong one can damage the monitor. Nothing is
   copied from another model because it looks alike.
2. **Never implement or trigger a firmware update.**
3. **Ask the owner before anything that changes what the screen shows**
   (input, split, corner picture, power, factory reset, menu lock). It takes
   their screen away. Reads are always fine.
4. **Do not install services yourself.** `install.sh` and `install.ps1`
   create a persistent service; the owner runs them. Test them in a sandbox
   (see "Testing" below).
5. **A command needs a live picture link** from the computer that runs
   `mando` to the monitor. No picture link, no control channel.
6. **Say what was verified and how.** Every claim in `docs/` is marked
   *run* (done on the real monitor), *read* (taken from the maker's
   program) or *inferred*. Keep that distinction when you add to them, and
   update `docs/status.md` when something moves from one to another.
7. **State the platform truth.** The Windows backend and the PowerShell
   scripts compile or parse and were never run. Linux ran on two boards only
   (a Radxa Zero 3W and a ROCK 5B+, both over HDMI). Say so until that
   changes.
8. **Never run the maker's program** (Evnia Precision Center). It is read,
   not executed.

## Map

```
AGENTS.md                 this file
README.md                 for the person who uses the tool
LICENSE                   Apache License 2.0
CONTRIBUTING.md           setup, branches and pull requests, Conventional Commits
.githooks/commit-msg      refuses a commit message that is not a Conventional Commit
install.sh, uninstall.sh  macOS and Linux: download or build, copy, service of the user
install.ps1, uninstall.ps1  Windows: the same (never run)
.github/workflows/test.yml      tests, script checks and (pull requests) a build of every target
.github/workflows/release.yml   on main only: release-please, and the release's files
.github/workflows/build.yml     the build of every target, called by the two above
.github/dependabot.yml          weekly pull requests for newer crates and actions
release-please-config.json, .release-please-manifest.json   its settings and the last version
src/
  main.rs                 command line, HTTP server, routes, who may connect
  profile.rs              the interfaces a monitor must provide
  settings.rs             what a setting is (code, kind, values, warning)
  monitors/mod.rs         the list of profiles; recognizing a display
  monitors/philips_49m2c8900/
    mod.rs                the profile: Screen, Keyboard and Sound implementations
    table.rs              its 78 settings
    layout.rs             its multi-command writes (input, second picture)
    evidence/             capability string, value snapshot, maker's names
  ddc.rs                  DDC/CI framing, retries, capability request
  macos.rs linux.rs windows.rs   one backend per system
  drm.rs                  the video connectors of Linux in sysfs, and the I2C bus of each
  computers.rs            the owner's computers: name, input, keyboard port
  outputs.rs              the video outputs, the chosen one, and which display a command goes to
  dashboard.rs            the settings the owner put on the Screen view
  addresses.rs            the addresses of this computer, followed while the server runs: the name and the certificate go with them
  tls.rs                  HTTPS with a certificate authority of this computer
  front.rs                front of the server on macOS and Linux: bounds callers, times and request sizes, answers TLS, redirects HTTP to HTTPS
  mdns.rs                 answers the name mando.local on the network
  page.html               the whole web page (HTML, CSS, JS in one file)
  usb.html                an experiment, never run (see the Philips doc)
  icon*.png icon.svg manifest.webmanifest   the page as an installable app
docs/
  architecture.md         how the program is put together; CLI and HTTP API
  adding-a-monitor.md     step-by-step guide for a new model
  ddc-ci.md               the protocol as this program speaks it, and its traps
  philips-49m2c8900.md    everything known about the one supported monitor
  platforms.md            macOS, Linux (and the Radxa board), Windows
  releases.md             how a release is made, and what the installers check
  status.md               what was run, what was not, what is open
tools/
  README.md               what each tool is for
  ddc-probe.c, echo-check.sh     raw DDC from a Mac, to examine a monitor
  vendor-program/         scripts that read a maker's .NET program
  radxa/                  device-tree overlay and SD-card setup for the board
```

## Build, test, run

```
cargo build --release              # the program: target/release/mando
cargo test                         # 79 tests, no monitor needed
cargo audit                        # known flaws in the crates: none on 2026-12-24
PATH=$HOME/.cargo/bin:$PATH cargo check --target x86_64-pc-windows-gnu
                                   # Windows compiles (rustup's cargo has the target)
shellcheck install.sh uninstall.sh
mando monitor                      # which monitor was found, what it can do
mando status                       # read-only: keyboard port and layout
mando serve --http-port 7799       # a test server; stop it by its PID after
```

There is no cross-check for Linux from the Mac any more: HTTPS pulled in
`ring`, which needs a C cross-compiler. Linux is built on the Radxa itself
(`docs/platforms.md`).

## Testing without touching the screen

- **Unit tests** use a made-up monitor (a `Link` that records writes). Add
  one for any new write sequence. In the tests the whole program has the
  displays of `outputs::fake` in place of the system's: set them with a
  `Desk`, and ask over HTTP.
- **Reads on the real monitor** are safe: `status`, `monitor`, `list`,
  `get`, `outputs`.
- **The page** is tested in headless Chrome against either a real test
  server (reads only) or a small stand-in server that fakes the API, so
  drags and clicks send requests without reaching a monitor. After every
  page change, extract the last `<script>` of `page.html` and run
  `node --check` on it.
- **The installers** are tested with a fake `HOME` and a stand-in
  `launchctl` or `systemctl` first on `PATH` that starts the copied program.
  A stand-in `curl` and `gh` play a release and its attestation; without
  them, pass `--from-source` so that the test does not depend on GitHub.
  That exercises the whole script without creating a real service.
- **Writes that change the picture** need the owner's yes, in words, for
  that specific test.
- Stop only processes you started, by PID. If a test wrote into the real
  configuration folder (for example `serve --https` creates
  `authority.crt` there), set `MANDO_TLS`, `MANDO_COMPUTERS`, `MANDO_DASHBOARD`
  and `MANDO_OUTPUT` to a scratch path instead, and clean up what you
  made. Every command that talks to the monitor also makes the empty file `mando.lock` there; for a test
  that must leave the folder alone, give it a scratch `HOME`.

## Conventions

- Settings and values are lower-case words with dashes (`picture-mode`,
  `hdmi-1`, `usb-up`). The command line, the HTTP API and the page all use
  the same words.
- An error of kind `InvalidInput` is the caller's fault (HTTP 400),
  `NotFound` is 404, anything else is the monitor not answering (503).
- A setting with a `warning` needs `--yes` on the command line or
  `"confirmed": true` over HTTP.
- The code above `src/monitors/` names no monitor and no setting, except
  the word `kvm` for the command of that name.
- Work happens on a branch and ends in a pull request; commit messages and
  pull request titles are Conventional Commits (`CONTRIBUTING.md`).
- Comments say why, not what. Dependencies are few on purpose; the two
  HTTPS crates are excluded on Windows.
- Docs and messages are written for the owner in plain words. When you ask
  the owner to approve an action, end with the question in its own
  paragraph and name the action.

## Where to go for a task

| Task | Start here |
| --- | --- |
| Support another monitor | `docs/adding-a-monitor.md` |
| Add or fix a setting of the Philips | `docs/philips-49m2c8900.md`, then `table.rs` |
| A new command or HTTP route | `docs/architecture.md`, then `main.rs` |
| Change the page | `docs/architecture.md` ("The page"), then `page.html` |
| A monitor that answers oddly | `docs/ddc-ci.md` |
| A new system or board | `docs/platforms.md` |
| Releases, or what an installer trusts | `docs/releases.md` |
| Know what is safe to claim | `docs/status.md` |
