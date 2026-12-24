# Status

Last updated 2026-12-24. Update this file whenever something is run for
the first time or a claim changes.

## Verified on the real monitor (run)

| What | From |
| --- | --- |
| Recognizing the monitor by its model; `monitor`, `status`, `list` (78 settings), `get` | Mac and Radxa |
| Writes, each put back: `kvm`, `volume`, `menu-timeout`, `picture-mode`, `input` | Mac; `volume` and `menu-timeout` also from the Radxa |
| The Screen view (full, split, corner, drag and drop) and `POST /api/layout` | the owner, on an earlier build: "Everything works", with no list of what was tried |
| The page from other devices (the server for the local network, on the Radxa) | the owner |
| `serve --https`: certificate checked by name and by address with `curl` | Mac and Radxa (temporary servers) |
| `serve --bind lan --https` on ports 443 and 80, with plain HTTP on either sent to HTTPS; `serve` alone on port 80 refusing a caller from the network | Mac |
| `mando.local` answered by the program; plain HTTP redirected to HTTPS on the same port | Mac and Radxa (temporary servers), resolved from the other machine |

Quick settings on the Screen view: adding, moving and removing tiles by
real mouse drags, and their values read from the real monitor, in headless
Chrome against a test server on the Mac. No tile's control was used to
change a setting there (it is the same code as a row of Settings), and no
finger has dragged one.

## Written and not verified on the real monitor

- The fix for "keyboard moved, picture stayed" (skip a KVM write that
  changes nothing, wait 600 ms after one, read back and resend). The
  owner's installed build predates it.
- Any write through the profile interfaces (`Screen::write`,
  `Keyboard::write`) since the code was reorganized around profiles. Reads
  were run.
- Dragging with a finger on a phone.
- Installing the page as an app on a real device; trusting the HTTPS
  certificate on a real phone or browser.
- `factory-reset`, `menu-lock`, `pixel-refresh`, `reset-picture-mode`,
  `ambiglow-reset`, `pip-swap` from the command line, and most of the 78
  settings as writes.
- A port under 1024 on Linux.
- `/usb` (the WebUSB experiment).

- The sound following a computer (`audio-source` written by `arrange` and
  `switch`): the read is run, the write never. It changes what the owner
  hears: ask before trying it.

- Releases (`docs/releases.md`): release 0.1.0 was made by the workflow
  on 2026-12-24, with its notes, five programs and `SHA256SUMS`. The
  installer, piped from GitHub as the README says, downloaded it on a Mac,
  found its SHA-256 the released one and installed it (in the installer
  sandbox); the uninstaller piped the same way removed it.
- **Release 0.1.0 has no attestation**: it was made while the repository
  was private, where the workflow leaves that step out. With `gh` logged
  in, the installer therefore stops on 0.1.0 unless told
  `--attestation skip`. The attestation step and the installers' check
  of a real attestation have still never run; the next release is the
  first that can have one.
- What did run on GitHub (2026-12-24, pull request 2): the build of all
  five targets, and the unit tests on macOS, Linux and Windows. The
  macOS arm64 program built there read the real monitor on the Mac, and
  the Linux arm64 one read it on the Radxa (`mando status`). The unit
  tests are the only code that ever ran on Windows: they need no monitor
  and say nothing about the Windows backend reaching one.

## Never run at all

- The Windows backend, `install.ps1`, `uninstall.ps1`.
- `install.sh` and `uninstall.sh` against the real `launchctl` on macOS.
  They ran end to end in a sandbox on the Mac and on the Radxa (fake
  home, stand-in service command). On the Radxa the owner ran the real
  `install.sh`: the service was then seen running (for the local network, HTTPS on
  port 443, an earlier build), and later removed again; the owner gave no report in
  words.
- Linux on anything but the Radxa Zero 3W.
- A second supported monitor: the profile interfaces have one
  implementation.

## The owner's setup on 2026-12-24

- Radxa: nothing installed at the moment; the source is built in
  `~/mando`, and the owner runs `./install.sh` there. Ports under 1024
  are open on it.
- Mac: nothing installed, no server running.
- The project is not a git repository yet.

## Open questions and ideas

1. Confirm the Split to Full fix on the real monitor (ask first: it
   changes the screen).
2. A tray or menu-bar control. An installed web app cannot have one. The
   owner was offered two ways and has not chosen: shortcuts in the web
   app's manifest (Dock right-click), or a real `mando tray` with a tray
   library.
3. Release downloads: the installers are to fetch a GitHub release and
   verify its attestation instead of building.
4. Presets for the Screen view: the owner said "ignore this for now".
5. A password or token for `--bind lan` and `all`: offered, not wanted so far.
6. Which half is `main` in side by side, and the real corner-picture
   sizes.
7. Whether a computer can send the KVM command while its own display
   sleeps.
8. Which inputs have a live source: no command was found.
9. Labels of the page are keyed by the Philips setting names; a second
   monitor needs them per profile.
