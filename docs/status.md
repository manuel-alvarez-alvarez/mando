# Status

Last updated 2027-01-01. Update this file whenever something is run for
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

## The choice of the video output, 2027-01-01

Run on the Mac (M4 Max, macOS 27.3) with the real monitor on USB-C, its
only external display; a scratch home, reads only:

- `mando outputs` and `GET /api/outputs`: one output, `usb-c-3`, with the
  model of the monitor. `status` reaches the same monitor as the build
  before it, with no choice and with `usb-c-3` chosen.
- The choice kept over a restart of the server. `mando output auto` beside
  a running server: its next answer came from the monitor again.
- A choice of `hdmi-1`, where nothing is plugged in: `status`, `monitor`,
  `list` and `GET /api/state` failed with its name.
- The group "Video output" in headless Chrome against that server.

Run with made-up displays only, in unit tests over HTTP or in headless
Chrome against a stand-in server: two and more displays, one with no
profile, one that does not answer, one that is unplugged, and every open
page following a change to another monitor, also with a question open, in
the middle of a drag and with a change of the layout on its way.

Found by those checks and fixed: since the values are read together (pull
request 5), the page opened no question for a setting with a warning and
did not send it. With the fix the question opens and a "yes" writes once,
to the stand-in server; not run on the real monitor.

Not run: a second real display, a display on HDMI, a dock, a Mac other
than this one, unplugging the chosen monitor, the order of several
displays after a restart. Linux was type-checked from the Mac (with a
stand-in for the C compiler, so nothing was linked) and Windows compiled;
neither was run.

The list of the video outputs of Windows (2027-01-01) compiles and was never
run. Its names and its selection ran on the Mac only, in unit tests with
made-up monitors. No Win32 call of it ran. What it does is in
`platforms.md`.

## The video outputs of Linux, 2027-01-01

Run on the Mac with a made-up `/sys/class/drm` folder and made-up buses, in
unit tests: the list, the choice of a connector and the name of the output
in use. The opening of `/dev/i2c-*` has no test. How a connector leads to
its bus is *read* from the kernel source (`platforms.md`).

Run on the owner's ROCK 5B+ (kernel 7.3.11) with the overlay of
`platforms.md`, reads only: `mando outputs` (`HDMI-A-1` connected with no
model, `HDMI-A-2` not connected, the monitor on `i2c-9`), `mando monitor`
and `mando status` with no chosen output. The owner reported that it works,
with no list of what was tried.

Not run on a real Linux computer: choosing an output, and a connector that
leads to the bus of its monitor. The Zero 3W was not run with the list.

## The security review of 2026-12-24

What it changed is in `docs/architecture.md` ("Who may connect",
"HTTPS") and `docs/releases.md`. What was run, all on the Mac with
temporary servers and a scratch home, reads only:

- HTTPS on the new TLS (`rustls` 0.23 in `front.rs`): the certificate
  checked with `curl` and `openssl` under TLS 1.2 and 1.3, TLS 1.1
  refused; the page whole 20 times of 20, a read 40 of 40, two requests
  on one connection, the stream of events, the state of the real
  monitor; plain HTTP on either port sent to HTTPS.
- The page in headless Chrome under its new `Content-Security-Policy`:
  it drew the computers it had asked the server for.
- A request marked as of another site, another `Host`, and a `POST`
  without `X-Mando`: refused. 70 streams of events at once: 8 got a
  `503` (two older ones were still counted), the rest of the server
  answered meanwhile, and the threads were given back after.
- A caller that says nothing, or half a request, on the HTTPS ports:
  let go after 10 seconds. A handshake sent a byte every 3 seconds was
  at first not let go (the review of the change found it); with the fix
  it is closed at 10 seconds, on a temporary server and in a unit test.
- A caller that ends its TLS and sends 10,000 more bytes in the same
  piece: at first it kept a thread at full work and its place among the
  128 for ever (the review of the pull request found it). With the fix
  the server was idle after 5 of them and answered the next request, on
  a temporary server and in a unit test.
- A caller that sends a request and ends its side at once, by the end of
  TLS or of the connection: at first it got no answer (the same review).
  With the fix the page came whole 10 times of 10 each way, on a
  temporary server; the end of TLS also in a unit test.
- Only `GET` and `POST` are answered (`405` with `Allow: GET, POST` for
  `OPTIONS`, `HEAD`, `PUT`, `DELETE`), and a refused `4xx` `POST` no
  longer wakes the watcher while a `5xx` partial write still does (unit
  tests and live scratch server on macOS, plain HTTP and HTTPS).
- On macOS and Linux, `front.rs` stands in front of both plain HTTP and
  `--https`, buffering each complete request (head up to 16 KiB, else
  `431`; body up to 16 KiB, else `413`; `411` for `Transfer-Encoding`;
  `400` for non-ASCII, bare `\r`/`\n`, `Connection: upgrade`, or
  non-digit/conflicting `Content-Length`) within a 10-second whole limit
  per request before forwarding to `tiny_http`, and dropping connections
  after 60 seconds of silence between requests (`IDLE`) while open event
  streams stay open via 10-second server writes (unit tests and live
  scratch server on macOS, including `Content-Length` over `isize::MAX`,
  comma-list `Content-Length`, bare `\n` and `Connection: upgrade`
  smuggling attempts, dripped bodies/second heads, and `curl 8.14.1`
  sending a 2 KiB `POST` body without `Expect` and receiving `200 OK`
  without a wait).
- Config folders created by the program are mode 0700 and `computers.json`
  / `dashboard.json` are written atomically with mode 0600 under a
  process lock, following an existing symlink (unit tests on macOS).
  `install.sh` and `install.ps1` validate `MANDO_REPO` and escape the
  installed path in their service/Run entries (`install.sh` run in a
  sandbox on macOS; `install.ps1` parsed/checked only, never run).
- `cargo audit`: no known flaw in the crates (three before, all from the
  TLS of `tiny_http`).

Not run: the new TLS and plain HTTP `front.rs` on Linux or on the Radxa
(it is built there, not here) or from a phone or a browser other than
Chrome; the limit of 128 connections; a page that stops reading its
stream, other than in a unit test; the direct mDNS reply refused to an
asker beyond the local network;
`install.ps1` on Windows.

Left as it is, for the owner to weigh:

- An admitted caller can still occupy up to 128 `CALLERS` slots on macOS
  and Linux by keeping connections active (sending a valid request before
  the 60-second `IDLE` limit or opening event streams).
- On macOS and Linux, any local process on the computer can still reach
  the inner `tiny_http` loopback port directly on `127.0.0.1`, bypassing
  `front.rs` (*inferred* from `Server::http(("127.0.0.1", 0))`, not run).
- On Windows (where `front.rs` is not compiled, never run) and on the
  inner loopback port on macOS and Linux, `tiny_http 0.12` runs directly
  without connection caps, timeouts or a `Content-Length` limit. *Read*
  from `tiny_http 0.12.0` (`util/equal_reader.rs:62`, not run): when
  dropping any request whose stated `Content-Length` is over 1 KiB and
  unread (also a `GET` or a refused `403`/`405`), `EqualReader::drop`
  allocates `vec![0; remaining_to_read]` and reads until EOF in the worker
  thread—a value over `isize::MAX` panics the worker (8 such requests end
  all workers and `serve` exits with status 0, which systemd's
  `Restart=on-failure` does not restart), and a large value under
  `isize::MAX` can abort the process on OOM. `front.rs` blocks this for
  every network caller on macOS and Linux.

- No password with `--bind lan` and `all` (question 5 below): whoever is
  admitted can change every setting, `factory-reset` included.
- The certificate authority of `--https` can sign for any name. Who reads
  `authority.key` (mode 0600, the owner's files) can pass for any site to
  the devices that trust it. It could be limited to `.local` names and
  local addresses (name constraints); devices that trust the present one
  would have to trust a new one, and `--bind all` with a public address
  would not fit.
- With `--attestation auto` (the default) and no `gh`, a download is
  installed on its SHA-256 alone, which someone who can change the
  release can also change.
- Nothing checks the crates for known flaws by itself: `cargo audit` is
  run by hand. Dependabot proposes newer crates, but could not have
  fixed a crate that pins an old one.

## The name `mando.local` on the owner's Wi-Fi, 2026-12-26

The owner: the page by the name is flaky and does not come up on the
phone; by the address everything is fine. Measured (*run*) between the
Mac, on a cable, and the Radxa with release 0.1.2, on Wi-Fi at 5 GHz:

| Sent | Arrived |
| --- | --- |
| 300 pings to the board | 300 |
| 100 UDP packets to the board alone | 100 |
| 100 multicast UDP packets to the board | 57, and 57 again |
| 100 multicast UDP packets from the board, heard on the Mac's cable | 100 |
| the same, heard on the Mac's Wi-Fi (same channel, strong signal) | 85 |
| `mando.local` asked by multicast with `dig`, 40 times | 25 answered |
| the same from port 5353, as a phone asks, 40 times | 22 answered |
| the same sent straight to the board, 15 times | 15 answered |

So the Wi-Fi loses the packets sent to every device, and the board loses
more of them than the Mac. Why is not known: the router, the board's
radio (it reports the slowest receive rate, with power saving off), or
both. *Inferred*, not run: a device that looks for the board by its
address also starts with such a packet, and may wait a second for it.

The answerer now asks less of those packets (`docs/architecture.md`,
"The name"): *run* on the Mac alone. Not run: the new build on the
Radxa, a phone, and whether the name fails less often with it. Not
tried: the board on 2.4 GHz or in another place.

## The name and the certificate after a boot, 2027-01-01

After a boot of the ROCK 5B+ (`--bind lan --https`) the
page answered by its address, `mando.local` got no answer and the
certificate did not have the address. The cause, *run* (the log of that
boot, read on the board), in seconds from its start:

| Second | What |
| --- | --- |
| 12.23 | `network-online.target` is reached |
| 12.72 | `mando` starts, finds no address, and says "mando.local is not answered: no network takes multicast" |
| 14.70 | the cable gets 192.168.1.142 from the router |

The program read its addresses once, at the start. The unit said
`After=network-online.target`. A service of the user cannot wait for a
target of the system (*inferred* from how systemd keeps the two apart),
and here that target came before the address, so waiting for it would not
have helped. `install.sh` no longer writes that line. The program follows
the addresses instead (`architecture.md`, "The name").

*Run* on the ROCK 5B+ with a temporary server in a network made for the
test (`unshare`, with a second made-up computer that asks by multicast),
in one process from start to end: no network, then an address, another
address on the same card, an address on another card, and that card
removed and made again. After each, within 6 seconds, the name was
answered with the present address and the certificate had it; the files of
the authority stayed the same. The build installed there, in the same
test, answered none.

*Run* on the Mac with a temporary server on its real network and a
stand-in `ip` that gave first no address and then the real one: `dig
@224.0.0.251 -p 5353 mando.local` got no answer and then the address, and
`openssl s_client` accepted the certificate for it under the authority.

*Run* on the ROCK 5B+: `install.sh --from-source` in the sandbox, with
a stand-in `systemctl` and `loginctl`.

Not run: a boot of the ROCK 5B+ with the new build as its service, a real
new lease or a real change from Wi-Fi to cable, the real network of the
Mac going down and up, and a phone. A device that kept the old address
may use it for up to 75 minutes (`KEPT`), as before.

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
- Linux on anything but the Radxa Zero 3W and the ROCK 5B+.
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
