# mando

A remote control for your monitor, from any computer or phone at home.

![The Screen view: two computers side by side, the keyboard and the sound with the laptop, and quick settings under the screen](docs/images/screen.png)

`mando` (Spanish for "remote control") decides which computer is on which
part of the screen, moves the keyboard, the USB devices and the sound with
it, and reads and changes every other setting of the monitor. It is one
small program with a command line and a web page.

## Supported monitors

| Monitor | Divide the screen | Keyboard and USB | Sound | Settings |
| --- | --- | --- | --- | --- |
| Philips Evnia 49M2C8900 | Full, Split, Corner (3 sizes, 4 corners) | USB-C or USB upstream | follows the computer | all 78 |

The monitor is recognized by the model it reports, so nothing has to be
chosen by hand. On a Mac or a Linux computer with several displays you can choose the output. A monitor that is not in the table is not touched: `mando` sends
a monitor only commands known to be its own. Another model is one folder
of code and one line: see [`docs/adding-a-monitor.md`](docs/adding-a-monitor.md),
and [`docs/philips-49m2c8900.md`](docs/philips-49m2c8900.md) for all that
is known about this one.

## Quick start

On a Mac or a Linux computer that has a picture on the monitor:

```
curl -fsSL https://raw.githubusercontent.com/manuel-alvarez-alvarez/mando/main/install.sh | sh
```

Then open **http://localhost** on that computer. That is all: the page
starts with your session from now on, for your user, and no administrator
was asked.

To use it from your phone and every other device at home, install it for
your network instead, and open **https://mando.local** anywhere:

```
curl -fsSL https://raw.githubusercontent.com/manuel-alvarez-alvarez/mando/main/install.sh | sh -s -- --bind lan --https
```

The page has **no password**: with `--bind lan`, anyone on your network
can change the monitor.

To take it away again:

```
curl -fsSL https://raw.githubusercontent.com/manuel-alvarez-alvarez/mando/main/uninstall.sh | sh
```

The installer downloads the released program for your computer and
installs it only if its SHA-256 is the one the release states. Rather
read a script before running it? Clone the project and run `./install.sh`
there; it does the same.

## What it looks like

| Every setting of the monitor, with a search | On a phone |
| --- | --- |
| ![The Settings view: the groups of settings at the left, and the picture settings with sliders, lists and switches](docs/images/settings.png) | <img src="docs/images/phone.png" width="260" alt="The Screen view on a phone: one computer on the whole screen and another in a corner"> |

- **Screen**: Full, Split or Corner. Drag a computer onto any part of the
  screen; tap a picture to send the keyboard to its computer. Where the
  monitor can choose whose sound it plays, the sound goes with it.
- **Quick settings**, under the screen: the settings you use most, as
  tiles. Choose "Add settings", then drag a setting to its place; drag a
  tile to move it, or back down to take it off. Every device shows the
  same ones.
- **Settings**: the video output that leads to the monitor
  (Automatic, or one you choose), your computers (a name, the input of its picture, the USB
  port of its keyboard), every setting of the monitor with a search, and
  how to install the page as an app with its own icon.
- Light and dark, and it installs as an app on a phone or a computer.

## Install, in full

From a copy of the project:

```
./install.sh                          # macOS and Linux; asks who may use the page
./install.sh --bind lan --https       # for your network, at https://mando.local
./uninstall.sh                        # --all also removes your computers list and the certificate
```

Windows (experimental; no HTTPS there):

```
powershell -ExecutionPolicy Bypass -File install.ps1 [-Bind host|lan|all] [-HttpPort N] [-Version V] [-FromSource] [-Attestation auto|require|skip]
powershell -ExecutionPolicy Bypass -File uninstall.ps1 [-All]
```

Where GitHub's `gh` is installed and logged in, the scripts also check
GitHub's attestation that the project's release workflow built the
program. Where there is no release to download, they build the program
from the source, which needs Rust (https://rustup.rs). More in
`docs/releases.md`.

| Option | Meaning |
| --- | --- |
| `--bind host` | the page for this computer alone |
| `--bind lan` | also for the devices of your local network |
| `--bind all` | for every network this computer is on, and any caller |
| `--https` | HTTPS with a certificate this computer makes; plain HTTP then leads to it |
| `--http-port N` | in place of 80 |
| `--https-port N` | in place of 443; turns `--https` on |
| `--version V` | that release in place of the latest |
| `--from-source` | build from this source, download nothing |
| `--attestation auto\|require\|skip` | the attestation: checked where `gh` is (default), a condition of the install, or left out |

The page uses the ports of the web, 80 and 443, so its address needs no
port: `http://mando.local`, or `https://mando.local` with `--https`. The
program answers for the name `mando.local` itself, whatever the computer
is called.

If the name works one moment and not the next, the Wi-Fi is losing the
questions for it. The address of the computer in numbers always works,
for example `https://192.168.1.144`: tell your router to always give that
computer the same address, and keep it as a bookmark.

There is **no password**. With `lan`, anyone on your network can change
the monitor; with `all`, anyone who reaches the computer, from the
internet too if your router lets them in.

With `--https`, each browser warns until its device trusts this computer's
certificate, once. The page tells how under Settings, "Install as an app".

On Linux a port under 1024 needs one command as administrator; the
installer prints it, or choose other ports.

## The command line

```
mando status                  # the keyboard port, and how the screen is divided
mando monitor                 # which monitor this is, and what it can do
mando switch displayport      # that input alone (or a computer by its name), keyboard with it
mando kvm auto|usb-c|usb-up   # where the keyboard goes
mando list [group]            # every setting: its value and what it takes
mando get brightness
mando set brightness 60
mando set input hdmi-1 --yes  # a setting with a warning needs --yes
mando outputs                 # the video outputs of this computer, and the one in use
mando output usb-c-3          # every command to the monitor there; "auto" finds it by itself
mando computers
mando computer add Tower displayport usb-up
mando computer remove Tower
mando serve [--bind host|lan|all] [--https] [--http-port N] [--https-port N]
```

The monitor refuses some changes without an error, by its own rules (for
example the brightness while an HDR picture mode is on). `set` answers
with the value read back, so a refused change shows as the old value.

## What it needs

A live picture link from the computer that runs `mando` to the monitor:
the control channel (DDC/CI) is inside the video cable.

| System | Support | Released program |
| --- | --- | --- |
| macOS, Apple silicon and Intel | yes | yes |
| Linux, 64-bit ARM and PC | yes | yes |
| Windows, 64-bit PC | experimental | yes |

On a computer with more than one display, `mando` uses the first supported
monitor. To choose another, open Settings, "Video output", or run
`mando outputs` and `mando output <id>`. The choice stays after a restart.
If the chosen monitor does not answer, no other one is used in its place:
`mando output auto` returns to Automatic. The list of Linux ran on one
board, the list of Windows never on a real machine; `docs/platforms.md`
tells their limits.

Details for each system, and what is known to work, are in
[`docs/platforms.md`](docs/platforms.md) and [`docs/status.md`](docs/status.md).

## An always-on remote

A monitor listens for commands on every input, also on one it is not
showing. So the computer that runs `mando` does not have to be one of the
computers you work on.

The setup this project grew up with: a **Radxa Zero 3W**, a board the size
of a stick of gum, plugged into a spare HDMI input of the monitor and
powered over USB. It runs nothing but `mando`:

```
./install.sh --bind lan --https
```

From then on **https://mando.local** answers on the home network at any
hour, whichever computers are on, asleep or unplugged, and whichever
input the monitor shows. A phone on the sofa, the laptop, the desktop:
they all open the same page and see the same computers and the same quick
settings, because the board keeps them.

Any small Linux board with a video output should do. What it takes to
prepare one (the Radxa needed one small change to reach the control
channel over its HDMI port, a ROCK 5B+ a few more) is in
[`docs/platforms.md`](docs/platforms.md).

## More

- `AGENTS.md`: the rules and the map of the project, for whoever works on
  it (people and coding agents).
- `docs/`: architecture, the protocol, the Philips monitor, platforms,
  what was verified and what is open.
- `tools/`: for examining a monitor before adding it.

The program never updates firmware, and it sends the monitor only
commands that the monitor lists and its maker's own program names.

## License

Apache License 2.0: see [`LICENSE`](LICENSE). To contribute, read
[`CONTRIBUTING.md`](CONTRIBUTING.md).
