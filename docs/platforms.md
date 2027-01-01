# Platforms

| System | Backend | State |
| --- | --- | --- |
| macOS, Apple silicon | `src/macos.rs`: `IOAVService` of IOKit | run: every read, several writes, the server, HTTPS |
| Linux | `src/linux.rs`: `/dev/i2c-*`, address 0x37 | run on two boards, a Radxa Zero 3W and a ROCK 5B+, both over HDMI |
| Windows | `src/windows.rs` | compiles; never run |

The backend's `open(expected, chosen)` returns the link and the profile of
the display it recognized (`monitors::recognize`), and the `id` of its
video output. `outputs()` lists the outputs on all three systems.

## macOS

Works over USB-C (also through an external USB-C switch) on Apple silicon.
An Intel Mac has no such service and is not handled.

### The name of an output

The service of a display (`DCPAVServiceProxy`) does not say its connector.
The registry of IOKit does, in three steps, all reads of the registry:

1. Above the service, `role` names its display controller: `DCPEXT0`.
2. `AppleDisplayConnectionManager` has a `ConnectionMapping`, which gives
   each `role` an `Address`: `0.2.0`. The second number is the end of the
   display crossbar, the third the channel on it.
3. Above one `IODPPortService`, `dp-switch-dfp-endpoint` is that end and
   `dp-switch-parent` is the crossbar (its `AAPL,phandle`). `port-type`
   (2 is USB-C, 6 is HDMI) and `port-number` beside them name the
   connector: `usb-c-3`, "USB-C 3".

*Run* on one Mac only (MacBook Pro with M4 Max, macOS 27.3) with one
display, on USB-C: the port named is the one whose `DisplayHints` name the
monitor. What the numbers of `Address` mean is *inferred* from that one
case. The HDMI port was seen in the registry with nothing in it.

- The `id` is the connector's and not the monitor's: it stays after a
  restart, and a monitor moved to another port has another `id`.
- A later channel of a connector, as with a dock, adds its number:
  `usb-c-3-2`. *Inferred*, never run.
- Where a Mac does not say the connector, the display is named by a
  number, that of its controller: `display-1`. Whether that number stays
  the same after a restart is not known.
- The service is taken for a sign that the display is connected
  (*inferred*): the list has no output without one.

### Low ports

A port under 1024 can be bound without an administrator only when the
server listens on every address; `127.0.0.1:443` is refused. The program
handles it: see "Who may connect" in `architecture.md`.

## Linux

Without a chosen output the backend tries each `/dev/i2c-*`. A bus that refuses one write is left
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

### The outputs and their buses

The list of outputs (`src/drm.rs`) has each external connector of
`/sys/class/drm`: `card0-HDMI-A-1` is `HDMI-A-1`, with the `id` `hdmi-a-1`.
Its `status` file says whether a display is connected. Internal panels
(`eDP`, `LVDS`, `DSI`, `DPI`, `SPI`), `Virtual` and `Writeback` are left
out. A connector leads to its I2C bus in one of two ways:

1. A link named `ddc` in its folder points to the bus: `i2c-3`. The driver
   names the bus of the connector's control channel there (*read*:
   `drm_sysfs.c` of the kernel).
2. Without that link, a folder `i2c-7` inside it is the bus, as the AUX
   channel of a DisplayPort (*read*: `drm_dp_aux_register` of the kernel
   puts the bus under the device the driver gives, and `i915` gives the
   connector).

Some drivers say neither. The connector then shows no model, and a monitor
that answers on such a bus is in the list under the bus name, `i2c-5`.
The Zero 3W's HDMI may be one of these (*inferred*, not run).

The number of a bus can change after a restart, or when a module loads. A
chosen connector (`hdmi-a-1`) finds its bus again each time. A chosen bus
(`i2c-5`) can then be another bus: choose again.

A connector with no cable is asked nothing. A chosen connector opens its own
bus only.

*Run* on the ROCK 5B+ only: the list, with a connected and an empty HDMI
connector, a monitor on a bus with no connector, and Automatic finding it.
Choosing an output was not run on a real Linux computer.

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

### The owner's Radxa ROCK 5B+

RK3588, Armbian 26.11 (kernel 7.3.11), HDMI0 to an HDMI input of the
monitor.

Why it needs more than the udev rule:

- The HDMI controller's own I2C bus ("DesignWare HDMI QP") refuses 0x37
  (*read*: `dw-hdmi-qp.c` of the kernel).
- The trick of the Zero 3W does not work here. The HDMI DDC lines are on
  GPIO4 pins 15 and 16, I2C5 reaches 14 and 15, and I2C8 reaches 16 and 17
  (*read* from the device tree of the board).
- The HDMI driver takes no other bus for DDC (`ddc-i2c-bus`).

`tools/radxa/rock5bp-hdmi-ddc-gpio.dts` takes the two pins from HDMI and
drives them in software (`i2c-gpio`). HDMI can then no longer read the EDID
of the monitor, so the kernel gets it from a file. Save that file **before**
the overlay is on, while HDMI can still read it. On the board, in the folder
of the overlay:

```
cat /sys/class/drm/card0-HDMI-A-1/edid > monitor-edid.bin
sudo install -D -m644 monitor-edid.bin /usr/lib/firmware/edid/monitor.bin
printf '#!/bin/sh\n[ "$1" = prereqs ] && exit 0\n. /usr/share/initramfs-tools/hook-functions\ncopy_file firmware /usr/lib/firmware/edid/monitor.bin\n' | sudo tee /etc/initramfs-tools/hooks/monitor-edid
sudo chmod +x /etc/initramfs-tools/hooks/monitor-edid
sudo armbian-add-overlay rock5bp-hdmi-ddc-gpio.dts
sudo sed -i 's|^extraargs=.*|& drm.edid_firmware=HDMI-A-1:edid/monitor.bin|' /boot/armbianEnv.txt
sudo update-initramfs -u
sudo reboot
```

The `sed` line needs an `extraargs=` line in that file, and must run once.
Add the udev rule above as well. To undo the boot changes, also over SSH
with no picture:

```
sudo sed -i '/^user_overlays=/d; s| drm.edid_firmware=[^ ]*||' /boot/armbianEnv.txt
sudo reboot
```

The first command also removes any other overlay of yours from that line.

Then (*run*): the monitor is on the bus `i2c-hdmi0-ddc`, and `mando` lists
it under the bus name, here `i2c-9`. `HDMI-A-1` stays in the list with no
model, since sysfs still links it to the bus of the controller. That bus was
`i2c-9` before the overlay and `i2c-10` after it. Another screen on that
port gets the EDID of this monitor.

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
- The service of the Philips program selects its own monitor for private
  settings. The chosen video output does not change that: with two Philips
  monitors, `kvm` and the other private writes can reach the one that was
  not chosen.
- `--https` is refused: the TLS crates are not built for Windows.
- Not a Windows service: those run in a session without a screen, where
  the monitor interface returns nothing. The installer uses the user's
  `Run` key.

### The outputs of Windows (compiles, never run)

The list of the outputs compiles and was never run. What is said here is
*inferred* from the documentation of Microsoft.

- Each physical monitor is one output
  (`GetPhysicalMonitorsFromHMONITOR`). Its `id` comes from the device name
  of its Windows display (`GetMonitorInfoW`): `\\.\DISPLAY1` is
  `display-1`. A second monitor behind that display is `display-1-2`.
- The `id` is not the monitor's. Windows can give another number to a
  display, and its documentation states no order for the monitors behind
  one display. So a chosen output is asked its model for each command,
  which takes some seconds.
- A chosen output that is absent or names no model is an error.
- Automatic sends each command to the first monitor that answers it. With
  several monitors, that can be another one than the list marks as in use.

Check that it still compiles after a change:

```
PATH=$HOME/.cargo/bin:$PATH cargo check --target x86_64-pc-windows-gnu
```
