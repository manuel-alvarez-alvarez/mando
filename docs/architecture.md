# Architecture

One Rust binary, `mando`. It has a command line and, with `serve`, a small
synchronous HTTP server (`tiny_http`) that gives one web page and a JSON
API. Both end in the same functions of `main.rs`.

```
command line ─┐
              ├─ main.rs ── Profile (what this monitor is) ── Link (backend) ── DDC/CI ── monitor
HTTP + page ──┘                │
                               ├─ output.json (the chosen video output)
                               └─ computers.json (the owner's names; never sent to the monitor)
```

## The layers

**`Link`** (`profile.rs`): the control channel of one display. A backend
gives it: `get(setting) -> (max, current)`, `set(setting, value)`,
`model()`. It knows nothing about what a code means. Backends:
`macos.rs` (IOAVService, Apple silicon), `linux.rs` (`/dev/i2c-*`),
`windows.rs` (see `platforms.md`). macOS and Linux share the framing in
`ddc.rs`.

**`Profile`** (`profile.rs`): everything specific to one model of monitor.
Its table of settings, how a setting is written, and two optional parts:
`Screen` (inputs, layouts, reading and writing a `Layout`), `Keyboard`
(the KVM's ports) and `Sound` (which input the speakers play). The full field list is in `adding-a-monitor.md`.

**`monitors::recognize`**: finds the profile of a display. It asks the
display for its model (a standard capability request) and looks the model
up in every profile's `models`. An unknown model gets no further command,
and the error names the model. Inside one run (the server), the profile
found last is tried first with one read of its `probe` setting, which is
faster than asking the model again. On macOS that holds for a chosen
output and for a single display; among several without a choice each is
asked its model, since a display that answers the probe of another maker
would pass for the monitor. On Linux the probe goes to every bus, so with
two displays the other one also receives that read.

**`main.rs`**: `open()` returns `(Box<dyn Link>, &'static Profile,
Option<String>)`, the last being the `id` of the output in use. The profile
found last is kept with the choice it was found under, and does not hold
under another.
`channel()` holds a lock so that one command at a time reaches the monitor:
a mutex inside the process and a lock file (`mando.lock` in the
configuration folder) between processes. Two programs talking at once get each other's
replies. `profile()` must not be called while the channel is held.

## Video outputs

`outputs.rs`. An `Output` is an `id` (`usb-c-3`), a name, whether it is
connected, and the model of its display. Each backend gives
`outputs() -> io::Result<Vec<Output>>` and
`open(expected, chosen)`. macOS, Linux and Windows list their outputs (that of
Windows was never run). macOS and Windows give a list of
displays with their channels; `listed` and `opened` in `outputs.rs` decide
what is asked of which. Linux lists connectors: `drm.rs` reads them from
sysfs and says which bus leads to each (`platforms.md`).

- **The choice** is `{"output": id | null}` in `output.json` in the
  configuration folder, or in the file named by `MANDO_OUTPUT`. It is read
  for every command, so a choice made on the command line holds at once in
  a server that runs. No file, or `null`, is Automatic: the first output
  with a supported monitor. On Linux it is the first bus, in the order of
  the names in `/dev`, and the list has that order.
- **A chosen output that does not answer** is an error with its name. No
  other display is asked anything.
- **A file that makes no sense** is an error that names the file, not
  Automatic: a command could reach another monitor than the chosen one. A
  new choice replaces it.
- **The list** asks each display its model, the standard capability
  request, and nothing else. On Linux that is each bus of a connector that
  has no known empty socket, and each bus with no connector.

## Settings

`settings.rs` defines a `Setting`: `name`, `group`, `code` (`Vcp(u8)`
standard, or `Tpv(u8)` for the private codes of TPV-built monitors),
`kind`, `part`, `warning`, and the maker's own name for it.

| Kind | Meaning |
| --- | --- |
| `Range { min, max }` | a number; without `max`, up to the maximum in the monitor's reply |
| `Choice(values)` | one of the named values |
| `Action(value)` | the monitor does something when this value is written; nothing to read |
| `Command(values)` | an action that takes one of several named values |
| `Info` | read only |
| `Wide(code)` | read only, with its upper 16 bits in a second code |

`part` (`Whole`, `Low`, `High`) is for a code that holds two settings in its
two bytes. `set` reads the value back after writing, so a change the
monitor silently refuses shows as the old value. A setting with a warning
is not read back.

## Screen and keyboard

A `Layout` is `{mode, main, second, size, place}` in words. `mode` is
`off` (one picture), `pip` (a small second picture in a corner) or `pbp`
(two side by side). `arrange` in `main.rs` handles `POST /api/layout`:

1. read the current layout;
2. if a keyboard port was asked and it differs from the current one, write
   it and wait `Keyboard::settles()`;
3. write the layout (`Screen::write`, which sends only what changed);
4. wait, read back, and send the whole layout once more if the monitor
   still has another mode or input.

5. if the profile has `Sound`: when the request moved the keyboard, or
   made another picture the only one, make the monitor play that
   computer's input (`heard`, `sound_to`). With two pictures it is the
   one whose computer got the keyboard. A change of size or corner leaves
   the sound alone, so a choice made by hand in Settings survives it. A
   sound that does not follow does not fail the request.

`switch` does the same after its write.

Steps 2 and 4 exist because of reports from the real monitor; see the
Philips doc, "Commands after a KVM write".

## Computers

`computers.rs`. A computer is a name, the input of its picture and the USB
port of its keyboard (or none). No two computers share an input. The list
lives in `computers.json` in the configuration folder
(`~/Library/Application Support/mando`, `~/.config/mando`,
`%APPDATA%\mando`), or in the file named by `MANDO_COMPUTERS`. Without a
file, the profile's `cabling` gives the defaults. Nothing of it goes to the
monitor; it only lets `switch` and the page move the keyboard with a
picture and show names.

## Command line

```
mando status
mando monitor
mando list [group]
mando get <setting>
mando set <setting> <value> [--yes]
mando kvm <auto|usb-c|usb-up>
mando switch <input|computer>
mando outputs
mando output <id|auto>
mando computers
mando computer add <name> <input> <port|none>
mando computer remove <name>
mando serve [--bind host|lan|all] [--https] [--http-port N] [--https-port N]
```

The ports are the web's, 80 and 443, unless `--http-port` or
`--https-port` name others (`--https-port` turns `--https` on). There is
no `install` command: the scripts at the root do that.

## HTTP API

All JSON. A `POST` must carry the header `X-Mando` (any value) and, if it
has an `Origin`, that origin must be the server's own.

| Route | What |
| --- | --- |
| `GET /` | the page |
| `GET /api/state` | `{"monitor": id, "output": id \| null, "kvm": port, "sound": input \| null, "layout": {mode, main, second, size, place} \| null}`. Always read from the monitor |
| `GET /api/events` | a stream of server-sent events. `data: {state}`: the state, when it changed, after any `POST`, and when a page comes; `data: {"error": ...}` while the monitor does not answer. `event: setting` with `data: {name, value, ..., by}`: a setting that a page changed, with the name that page sent in `X-Mando` |
| `GET /api/profile` | `{id, name, screen: {inputs, modes, sizes, places} \| null, keyboard: {ports} \| null, sound: {sources} \| null}` |
| `POST /api/layout` | any of `mode`, `main`, `second`, `size`, `place`, `keyboard` |
| `GET /api/settings` | the whole table |
| `GET /api/settings/<name>` | one value |
| `GET /api/values?names=a,b,c` | up to 16 values with the monitor found once: `{"values": [{name, value, ...} \| {name, error}]}`, in the order asked. An unknown name fails the whole request (404); a setting the monitor does not answer has `error` and the others are read all the same |
| `POST /api/settings/<name>` | `{"value": "60"}`, plus `"confirmed": true` for a setting with a warning |
| `POST /api/kvm` | `{"mode": "usb-c"}` |
| `POST /api/switch` | `{"input": "<input or computer name>"}` |
| `GET /api/outputs` | `{"chosen": id \| null, "active": id \| null, "outputs": [{id, name, connected: true \| false \| null, model: text \| null, supported}]}`, also when no monitor answers. `chosen` is null for Automatic; `active` is the output in use, null when none answers. A chosen output that the system does not report is in the list with `connected: false` |
| `POST /api/outputs` | `{"output": id \| null}`: keeps the choice and answers as the `GET`. An output that is not in the list is a 400, and the old choice stays |
| `GET /api/computers` | `{computers: [{name, input, keyboard}], inputs, ports}` |
| `POST /api/computers` | `{"computers": [...]}`: the whole list, checked, then kept |
| `GET /api/dashboard` | `{"settings": [names]}`: the quick settings of the Screen view, in order |
| `POST /api/dashboard` | `{"settings": [names]}`: the whole list; each must be a setting of this monitor; at most 24 |
| `GET /icon.svg`, `/favicon.ico`, `/icon-192.png`, `/icon-512.png`, `/apple-touch-icon.png`, `/manifest.webmanifest` | the page as an app |
| `GET /ca.crt` | with `--https` only: the certificate a device must trust |
| `GET /usb` | an experiment; see the Philips doc |

## Who may connect (`Door` in `main.rs`)

`--bind` says whom the server is for:

| `--bind` | Listens on | Admits callers | Names it answers to |
| --- | --- | --- | --- |
| `host` (default) | 127.0.0.1 | this computer | `localhost`, `127.0.0.1`, `[::1]` |
| `lan` | every address | this computer and private addresses | those, any address in numbers, the computer's name, `mando.local` |
| `all` | every address | anyone | the same as `lan` |

There is **no password**: the owner chose that, knowing that with `lan`
anyone on the network, and with `all` anyone who reaches the computer, can
change every setting.

macOS gives a port under 1024 without an administrator only to a server
on every address. So for `host` with such a port the program listens on
every address there and the door alone refuses the others (`listens_on`).

What stops a web page elsewhere from driving the monitor through the
browser of someone at home (DNS rebinding and cross-site requests):

- the `Host` must be `localhost`, an address written as numbers, or this
  computer's name with or without `.local`;
- only `GET` and `POST` are answered (`405` with `Allow: GET, POST` for
  everything else);
- a `POST` needs the `X-Mando` header and a matching `Origin`; only a
  `POST` that was not refused (`< 400` or `>= 500`, so a partial write
  still updates other pages) wakes the watcher;
- a request to `/api/` that a browser marks as coming from another site
  (`Sec-Fetch-Site` other than `same-origin` or `none`) is refused, also a
  read: its answer could not be read there, but the request alone would
  make the monitor be read or hold a stream of events open;
- every answer forbids showing the page in a frame (`X-Frame-Options`,
  `frame-ancestors 'none'`), where a click could be led onto one of its
  buttons, and its `Content-Security-Policy` lets the page load and call
  nothing but this server. The page's script and style are in the page
  itself, so the policy has to allow inline ones.

What a caller that is admitted can do to the server itself is bounded: 64
streams of events at a time (`MOST_STREAMS`; the next gets a `503`), each
with a thread and a queue of 32 lines, so that a page that stops reading
is let go and holds neither the other pages nor a change. On macOS and
Linux, both plain HTTP and `--https` go through `front.rs`: 128
connections at a time on all ports together (`CALLERS`), 10 seconds for
the whole of a TLS handshake and 10 seconds for the whole head and body of
each request (`Until`: dripping bytes does not extend it, and on plain
HTTP the wait for the first byte is part of the first request's 10
seconds), 30 seconds for an answer to be taken, and 60 seconds of silence
between requests before a connection is let go (`IDLE`: only a complete
forwarded request or a write from the server resets it, so an open stream
of events stays open while silent connections end). Before forwarding any
request to `tiny_http`, `front.rs` buffers its whole head (up to 16 KiB,
else `431`) and body (up to 16 KiB, else `413`; `411` for
`Transfer-Encoding`; `400` for non-ASCII, bare `\r`/`\n`,
`Connection: upgrade`, or a `Content-Length` that is not one run of
digits or conflicts with another), using the same line and length rules
as `tiny_http` so workers never block on a slow caller and never see an
oversized `Content-Length`. Because `front.rs` buffers the body before
forwarding, a client that sends `Expect: 100-continue` (such as older
versions of `curl`, *inferred*; `curl 8.14.1` sent no `Expect` for a
2 KiB body and was answered without a wait, *run*) waits for its own
continue timeout before sending the body unless `Expect` is omitted
(browsers do not send `Expect`). A caller that ends its side after a request
still gets the answer: only the way to the server is closed then.

`Sec-Fetch-Site` is sent by browsers only over HTTPS or to `localhost`.
Over plain HTTP with `--bind lan` or `all`, under a name or an address of
the network, a read from another site is therefore not refused; a `POST`
is, by the header and the origin.

One command at a time goes to the monitor, also between two copies of the
program: a lock on the file `mando.lock` in the configuration folder
(`channel` in `main.rs`). Not in the folder of temporary files, which on
Linux every user writes to: there another user could hold the lock for
ever, or put a link in its place. The protection rests on the mode of the
file, 0600, which is forced also on one that was there: a lock of this
kind needs no more than to open the file, for reading too. A folder that the program makes (for the lock, the authority, the
computers or the dashboard) is 0700; one that was there keeps its mode.
`computers.json`, `dashboard.json` and `output.json` are written through a sibling
temporary file (mode 0600) and renamed into place under a lock of this
process (following an existing symbolic link so the link is kept, which
places the temporary file beside the link's target so the rename stays
atomic; leftover temporary files older than an hour from a killed run are
removed on later saves, and a CLI edit beside a running server is still
last-write-wins without tearing).

The port may be left out of `Host` when it is the scheme's own (80, 443).

## The name `mando.local` (`mdns.rs`, not on Windows)

With `--bind lan` or `all` the program answers multicast DNS questions for `mando.local`
itself, with the address of this computer that faces the asker. So the
page has the same address on every network, whatever the computer is
called, and no name service has to be installed. It shares UDP port 5353
with the system's own answerer (`socket2`, `SO_REUSEPORT`).

The addresses are followed while the server runs (`addresses.rs`): the
list of the system is read every 5 seconds (`ip`, or `ifconfig` where
there is none), and the answerer joins the networks of that list and
answers with it. So the network may come up after the program, and an
address may change, with no restart. A start with no network is no error:
the server says that it is waiting for an address, and says with which
addresses the name is answered when there are some and after each change.
A list that could not be read leaves the last one in use. What fails (the
port, a network that takes no multicast, the certificate below) is tried
again at the next look. `Follower` takes its list from a function, so a
test gives it addresses without a network.

It is deliberately minimal: it answers that one name (an A record, and an
NSEC record saying there is no IPv6 address), and does not probe, announce
or defend the name. Two computers that both serve beyond themselves on one
network both answer; which one a device reaches is then not defined. The
`Door` accepts `mando` and `mando.local` as names of the server, and the
HTTPS certificate covers them.

A question is sent to every device at once, and a Wi-Fi sends such a
packet a single time, with no check that it arrived. On the owner's
network the board heard 57 of 100 of them (see `docs/status.md`), and
the name then fails or takes seconds. The program cannot hear a question
that did not arrive; it does two things so that fewer are needed:

- A multicast DNS program keeps the answer for 75 minutes (`KEPT`), not
  the two minutes usual for the name of a computer. The price: after the
  address changes, or the server moves to another computer, a device may
  use the old address that long.
- A question that allows it (the upper bit of its class, which Apple's
  systems set on a first question) is answered to the asker alone as
  well as to everyone. A Wi-Fi sends a packet for one device again until
  it arrives.

Verified (*run*) with the system resolvers of macOS (the Mac resolving a
board on the network, and itself). The direct reply to an asker that is
not a multicast DNS program (a question from another port than 5353):
*run* with `dig` from the Mac against release 0.1.2 on the Radxa, 15 of
15 when sent straight to the board. The answer to the asker alone and
the 75 minutes: *run* on the Mac against a test server on the same Mac
(5 of 5, read from the packet), and not on the Radxa nor from a phone.
An asker that is no multicast DNS program keeps its answer for two
minutes, as before. An answer to the asker alone, of either kind, goes
only to an address of a local network: the address of a question can be
written by anyone, and the program answers no stranger in another's name.

## Front and HTTPS (`front.rs`, `tls.rs`, not on Windows)

On macOS and Linux, `front.rs` stands in front of `tiny_http` for both
plain HTTP and `--https`, applying `Door::admits`, connection and time
bounds, and request head/body size limits before anything reaches the
loopback server. With `serve --https`, `front.rs` holds both ports: on the
HTTPS port, a connection that starts with a TLS handshake is answered in
TLS there (`rustls`, TLS 1.2 and 1.3), and its complete requests are
passed in the clear to the loopback server. A plain HTTP request, on the
HTTP port or on the HTTPS port, gets a `307` to the same name and path
with `https://` and the HTTPS port, but only under a name the `Door` knows
and only for the port it came to (no open redirect). The computer keeps a
certificate authority of its own (`authority.crt`, `authority.key` with
mode 0600, forced at each start also on a key that was there) in the configuration folder, or in the folder named by
`MANDO_TLS`. At each start, and each time the addresses change, it signs a
certificate (800 days; Apple refuses more than 825) for `localhost`, the computer's name with and without
`.local`, and every IPv4 address the system lists. A device trusts the
authority once; the page explains how under Settings, "Install as an app".
The new certificate has the same authority, so a device that trusts it
does nothing. New connections get it and open ones stay. The authority is
read once, at the start: a file lost while the server runs does not make
another. With no address at all the last certificate stays. With `--bind
host` there are no addresses in it and nothing is followed.

Built with `rustls` and `rcgen`. Both compile C code (`ring`), so they are
target-gated out of the Windows build. The TLS is not the one of
`tiny_http` (its `ssl-rustls` feature): that one is pinned to a `rustls`
of 2023 with known flaws (RUSTSEC-2024-0336: a caller could make a
connection spin for ever), and `cargo audit` is clean without it.

## The page (`page.html`)

One file: HTML, CSS and JavaScript, compiled into the binary. No build
step, no framework.

- **Screen view**: a drawing of the screen whose parts are the pictures.
  Full, Split and Corner buttons; pictures and "Not on screen" cards are
  dragged with pointer events (mouse or finger); a tap on a card then on a
  picture places it; a tap on a picture moves the keyboard to its computer.
  A picture is named by its computer first, the connector small under it.
  One picture alone always takes the keyboard. A Reload button reads the
  monitor again.
- **Keyboard and sound on a picture**: the picture whose computer has the
  keyboard wears an amber "Keyboard" pill and an amber band at its foot
  (`.keyed`); the picture whose input the monitor plays wears a violet
  "Sound" pill and band (`.heard`, from `sound` of the state). One picture
  can wear both: two pills, two bands, the keyboard's lowest.
- **Quick settings** (under the screen drawing): the settings the owner
  chose, as tiles. "Add settings" / "Edit" opens a shelf with every other
  setting, by group, with a search. A setting is dragged from the shelf to
  its place, a tile is dragged to another place, or down to the shelf to
  leave; a tap on a shelf setting adds it at the end, and each tile has
  buttons to move earlier, later and off (the keyboard's way). While
  editing, the tiles' controls are inert. A tile is a second `makeRow` of
  the same setting (`tile` argument, ids `q-<name>`); the tile and its row
  in Settings show each other's value. The list is kept by the server
  (`dashboard.rs`, `dashboard.json` beside `computers.json`, or the file
  named by `MANDO_DASHBOARD`), so every device has the same board.
- **Reading values**: rows that come into view are queued (`queue`) and
  read eight at a time through `/api/values`. Finding the monitor costs
  more than a read (about 0.4 s against 0.06 s on the Radxa), so one
  request a setting was mostly that cost, repeated. A row without an
  answer in the lot falls back to its own request, with its three tries
  and its "Ask again".
- **Settings view**: fixed groups "Video output", "Computers" and
  "Install as an app", and one group per `group` of the table, with a
  search.
- **Video output**: Automatic and each output of the server's computer,
  with its model and whether it is connected; "In use" marks the active
  one. An output with no supported monitor cannot be selected, and the
  group is hidden when the list is empty. While the monitor does not
  answer the other groups rest and this one does not, since the choice can
  be what is wrong. A page whose state comes from another output than
  before loads itself again, so every open page shows the new monitor,
  also in the middle of a drag, a change or a question (`moved`). Any other
  state that comes then is asked for again after it (`catchUp`), since the
  server tells each state once. After the "yes" to a warning the page asks
  for the state before it writes: the question was about the monitor it
  was drawn for.
- It asks `GET /api/profile` first and draws only what the monitor can do.
  A profile without `screen` gets the Settings view alone.
- Labels and help texts are in the object `COPY`, keyed by setting name. A
  setting with no entry shows under its table name.
- Theme: every color is defined once with `light-dark()`; three buttons
  (light, system, dark) set `data-theme` and keep it in `localStorage`.
- It polls the state every 5 s and again when the tab becomes visible.

## Many devices at once

Eight threads take the requests (`WORKERS`, `respond`). The monitor still
takes one command at a time, which `channel` sees to, but the page, its
files and every answer that needs no monitor do not wait behind a read of
it. With one request at a time, each device waited for the reads of all
the others: with four pages open, the page itself took 1.5 s to arrive
(run, on a Mac).

The state is pushed, not asked for. A page that can be seen keeps
`GET /api/events` open, a stream of server-sent events; the open ends of
those requests are the `LISTENERS`. One thread (`watch`) reads the state
every 10 seconds while a page listens, and writes it to every page when it
differs from what it told last. A `POST` wakes it at once, so what one
device changes shows on the others within a read. A page that comes
wakes it too. With no page listening the monitor is left alone. A line that says nothing goes out on the quiet rounds; it
keeps the stream open and finds the pages that left.

One read of the state is seven reads of the monitor, most of a second on
the Radxa; when every page asked every 5 seconds, a few open pages kept
the monitor busy. A page hidden behind another tab closes its stream and
opens it again when it is seen. The page asks on no schedule of its own:
a stream that broke opens again by itself, and each failed try counts as
an answer missed, so a server that is gone shows as such.

A setting changed on one page is told to all of them as an event of its
own (`changed`, `tell`), with what the monitor answered and the name of
the page that asked. The other pages show it in the setting's row and
tile, and read again what that setting changes besides itself; the page
that asked ignores it, since it has the answer already.

`GET /api/state` itself always reads the monitor: the Reload button and
the page's first question use it.

## Installers

`install.sh` (POSIX sh; macOS and Linux) and `install.ps1` (Windows) do the
same steps: get the program (the release for the computer, its SHA-256
and attestation checked, or a build from source: `docs/releases.md`),
check the monitor answers, copy the program
to the user's folder, create a service of the user, wait for the page to
answer, print the addresses. `uninstall.sh` / `uninstall.ps1` undo it;
`--all` / `-All` also removes the configuration folder.

| System | Program | Service |
| --- | --- | --- |
| macOS | `~/.local/bin/mando` | LaunchAgent `~/Library/LaunchAgents/mando.plist`, log `~/Library/Logs/mando.log` |
| Linux | `~/.local/bin/mando` | `~/.config/systemd/user/mando.service`; `loginctl enable-linger` so it starts at boot |
| Windows | `%LOCALAPPDATA%\mando\mando.exe` | a value under the user's `Run` key (a Windows service has no screen session, and the monitor interface needs one) |

Getting the program is one function in each script (`program_from_source`,
`Get-ProgramFromSource`). Today it builds from source. The owner plans to
replace it with a download of a GitHub release whose attestation is
verified before anything is installed; there is no repository yet.
