# Platforms

| System | Backend | State |
| --- | --- | --- |
| macOS, Apple silicon | `src/macos.rs`: `IOAVService` of IOKit | run: every read, several writes, the server, HTTPS |
| Linux | `src/linux.rs`: `/dev/i2c-*`, address 0x37 | run on one board only, a Radxa Zero 3W over HDMI |
| Windows | `src/windows.rs` | compiles; never run |

The backend's `open(expected)` returns the link and the profile of the
display it recognized (`monitors::recognize`).

## macOS

Works over USB-C (also through an external USB-C switch) on Apple silicon.
An Intel Mac has no such service and is not handled.

A port under 1024 can be bound without an administrator only when the
server listens on every address; `127.0.0.1:443` is refused. The program
handles it: see "Who may connect" in `architecture.md`.

## Linux

The backend tries each `/dev/i2c-*`. A bus that refuses one write is left
for last, which brought the first command from 6 s to under 1 s. The user
needs access to the device files, usually by the group `i2c`:

```
# /etc/udev/rules.d/60-i2c.rules
KERNEL=="i2c-[0-9]*", GROUP="i2c", MODE="0660"
```

A port under 1024 needs, once:

```
echo net.ipv4.ip_unprivileged_port_start=80 | sudo tee /etc/sysctl.d/50-low-ports.conf
sudo sysctl --system
```

HTTPS and the capability check for the model are built in; no `ddcutil`
is needed.

### The owner's Radxa Zero 3W

RK3566, Armbian (vendor kernel 6.1), micro-HDMI to an HDMI input of the
monitor. It runs the page for the whole network, so any device can drive
the monitor whichever input is shown.

What it took (*run*):

1. The HDMI controller's own I2C bus (`/dev/i2c-6`, "DesignWare HDMI")
   reads the EDID and refuses 0x37 with `ENOTSUP`. That is the driver.
2. The same two pins can belong to I2C controller 5.
   `tools/radxa/hdmi-ddc-i2c5.dts` enables it and gives it to HDMI as
   `ddc-i2c-bus`: `sudo armbian-add-overlay hdmi-ddc-i2c5.dts`, reboot.
   The monitor is then on `/dev/i2c-5` and HDMI still reads its EDID.
3. The udev rule above.

Working with it:

- `ssh radxa` (an alias of the owner's). The owner named the board
  `monitor` and installed `avahi-daemon`, so it is also `monitor.local`;
  the page itself is at `mando.local`, which the program answers.
- `sudo` asks a password: only the owner can run it, in a real terminal.
- Source in `~/mando`. Build there: `. ~/.cargo/env; cargo build --release -j2`
  (two jobs: the board has little memory).
- Copy the source: `rsync -a --delete --exclude target ./ radxa:mando/`.
- The owner installs: `ssh -t radxa 'cd ~/mando && ./install.sh --bind lan --https'`.
- `tools/radxa/armbian-headless.sh` prepares a fresh Armbian SD card
  (Wi-Fi, user, SSH key) from a Mac. It asks for the passwords itself;
  an agent must not handle them.

## Windows (compiles, never run)

- Standard settings go through the Windows monitor interface
  (`GetVCPFeatureAndVCPFeatureReply`, `SetVCPFeature`).
- That interface cannot send a private payload. Private settings are sent
  to the local service of the Philips program (`PHL_SetOSD` over its
  WebSocket), which must be installed and running. A private setting
  cannot be read there.
- The model comes from the system's capability-string call, which reads
  the whole string and is slower. If the display says nothing, the first
  profile is assumed.
- `--https` is refused: the TLS crates are not built for Windows.
- Not a Windows service: those run in a session without a screen, where
  the monitor interface returns nothing. The installer uses the user's
  `Run` key.

Check that it still compiles after a change:

```
PATH=$HOME/.cargo/bin:$PATH cargo check --target x86_64-pc-windows-gnu
```
