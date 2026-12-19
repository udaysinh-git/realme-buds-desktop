# Unlinked: realme Buds Air6 and Air7 on Windows, macOS and Linux

realme sells earbuds with a dozen settings and gives you exactly one place to change them: an app on
your phone. Want noise cancelling on while you sit at the laptop the buds are playing from? Unlock the
phone, open realme Link, wait for it to find the buds it is already connected to, tap. Unlinked is the
desktop app they never made.

It sits in the tray and talks to the buds directly over Bluetooth, the same way realme Link does. On
Windows it idles at about 8 MB of memory and no CPU.

<img src="docs/screenshots/live-window.png" width="444" alt="The Unlinked window connected to a pair of realme Buds Air7">

## Buds Air6 support

The standard realme Buds Air6 is detected by its Bluetooth name (Air6 or Air 6).
Air6 Pro is a different model. On Windows with firmware 1.1.0.71, the Air6 reports
battery, wear state, ANC mode, EQ selection, custom EQs, switches and touch assignments.
The case can report an unknown charge while the buds are out. Air6 uses a generated
silver-and-orange render based on realme's product photos.

Select a saved custom preset, then use **Edit EQ** to adjust its six bands from
−6 to +6 dB. **Save & apply** writes the preset to the buds. Cancel discards the edits.
If the Air6 times out while loading the list, firmware 1.1.0.71 still offers Custom1
and Custom2 by slot number. Retry reads the EQ settings again. Editing requires
the actual band values from the buds. Dynamic Bass has its own
switch and one slider from −5 to +5. Game mode is the first tile. To check the seal,
wear both earbuds, pause playback and open **Earbud fit test**. Start test plays
a short sound. The test ends on a result, on leaving the screen or after 15 seconds.
Preset selection, a reversible 1 dB edit and the fit test were checked on Air6 hardware.
Other setting writes, including bass level and Game mode, remain unverified.

Air6 keeps EQ visible because its switch 0x1D does not establish support for the Air7
three-band controls. It skips the unanswered band and device-list requests and the
rejected ANC depth query. Dual connection is unavailable in this profile.
To run the optional hardware test, connect the Air6, quit other copies of Unlinked and run
`cargo test live_air6 -- --ignored --nocapture`.

On Windows, **⋯ → Find buds** opens the locator. It asks for confirmation before playing chirps through the Air6 stereo
output. The sound ramps up over 20 seconds, ends after 30 seconds and leaves
Windows volume unchanged. Keep both buds away from ears.
Playback requires fresh wear readings and at least one bud outside the case.
Stop, Back, closing the window or a reported in-ear event ends playback.
The native ring command was acknowledged but silent on firmware 1.1.0.71.

The full feature list below describes the Air7 (firmware 1.1.0.66).

## What it does

- Battery for the left bud, the right bud and the case, with charging state, under a photo of the
  buds that follows where they really are: docked in the case, in your ears or out. The tray icon
  gets a warning dot at 20% or lower.
- Noise control on one rail: Transparency, Off, Light, Medium, Deep and Smart. Also in the tray
  menu, so you can switch without opening anything.
- EQ: the four presets (Original sound, Deep Bass, Serenade, Clear Bass) and any custom EQs you saved
  in realme Link.
- Dynamic audio with its Low, Mid and High sliders.
- HD sound (LHDC 5.0 on the buds' side; desktop systems won't use LHDC), Volume enhancer and Game
  mode.
- Button settings: double tap, triple tap and press and hold, per bud.
- Dual-device connection on or off, and the list of devices the buds remember.
- Auto play/pause when you take a bud out, auto-answer calls.
- Find buds (plays a loud tone, so take them out of your ears first).
- Pick your buds' colour (green, grey, gold or purple) and the photos match.

## Status

| | Windows | Linux | macOS |
| --- | --- | --- | --- |
| Bluetooth | WinRT RFCOMM, tested on real buds | BlueZ over D-Bus (zbus), untested | IOBluetooth (objc2), untested |
| Tray | tray-icon, menu drawn by the app | ksni (StatusNotifierItem), untested | tray-icon with a native menu, untested |

On Windows, reading the buds' state and switching noise control are tested on real buds. The other
settings send the exact bytes realme Link sends, taken from a Bluetooth capture of the phone, but
most have not been tried from a computer yet. The Linux and macOS code compiles but has never run on
either system, so expect fixes the first time someone tries it.

| | Window closed | Window open |
| --- | --- | --- |
| Memory on Windows, buds connected | about 8 MB | about 9 to 10 MB |
| CPU when idle | 0% | 0% |

## Get it

Download the program for your system from the [latest release](https://github.com/udaysinh-git/realme-buds-desktop/releases/latest). It is a single file with the product photos built in. Pair the buds with the computer first, then start it. On Linux and macOS, make it executable first with `chmod +x`.

To build it yourself you need stable Rust. On Windows either the MSVC or the GNU toolchain works.

```
cargo test
cargo build --release
```

Then run `target/release/unlinked` (`unlinked.exe` on Windows).

- `--hidden` starts in the tray without opening the window.
- `--preview <dir> [--scale 1.5] [--no-assets]` draws every window state from fake data to PNG
  files in `<dir>` and exits. No Bluetooth is touched.
- `UNLINKED_NO_BT=1` runs the window and tray without starting Bluetooth.

Left click the tray icon to show or hide the window. Right click opens the menu: the six noise
control stops, Game mode, Open and Quit. Closing the window hides it to the tray and frees
everything it drew with. Starting the app a second time shows the window of the one already
running. The app waits if Bluetooth is off or the buds are elsewhere, and reconnects on its own
when they come back.

To start it with Windows, put a shortcut to `unlinked.exe --hidden` in `shell:startup`.

## Screenshots

The images below come from `--preview`, which draws each state from made-up readings.

| Both buds in ear | One bud out, battery low | Buds in the case |
| --- | --- | --- |
| <img src="docs/screenshots/home.png" width="260" alt="Home with both buds in ear"> | <img src="docs/screenshots/one-out-low.png" width="260" alt="One bud out of the ear with a low battery"> | <img src="docs/screenshots/in-case.png" width="260" alt="Both buds charging in the case"> |

| Dynamic audio with band sliders | Overflow menu with buds colour | Button settings |
| --- | --- | --- |
| <img src="docs/screenshots/dynamic-audio.png" width="260" alt="Dynamic audio on with three band sliders"> | <img src="docs/screenshots/menu.png" width="260" alt="Overflow menu with the colour list open"> | <img src="docs/screenshots/buttons.png" width="260" alt="Button settings for each bud"> |

| Volume enhancer warning | Tray menu |
| --- | --- |
| <img src="docs/screenshots/dialog.png" width="260" alt="Hearing warning before turning on the volume enhancer"> | <img src="docs/screenshots/tray-menu.png" width="200" alt="Tray menu with the noise control stops, game mode, open and quit"> |

The tray menu capture was taken with Bluetooth off, so its entries are greyed out. To render the
previews again, run `unlinked --preview <dir>` and copy the ones you want.

## Product photos

The photos in `assets/air7/` are built into the program. Only the ones the current state and buds
colour need are decoded, at display size, and they are freed when the window closes. An
`assets/air7` folder next to the program replaces the built-in set.

## Settings

The buds colour is kept in a small text file:

- Windows: `%APPDATA%\Unlinked\settings.txt`
- macOS: `~/Library/Application Support/Unlinked/settings.txt`
- Linux: `$XDG_CONFIG_HOME/unlinked/settings.txt` (default `~/.config/unlinked`)

## Linux and macOS notes

Linux notes: the tray needs a StatusNotifierItem host (KDE has one; GNOME needs the AppIndicator
extension). Bluetooth needs BlueZ 5 with the buds paired. The app registers a client profile for
the vendor UUID and asks BlueZ to connect it.

macOS notes: the app asks for Bluetooth access on first run. The RFCOMM channel runs on its own
thread with its own run loop, and writes go through `writeSync` from another thread; that is the
first thing to check if writes fail.

## Layout

| File | What it is |
| --- | --- |
| `src/proto.rs` | Frame encoding, command ids, reply parsing into `State` |
| `src/bt/mod.rs` | The session: refresh, subscribe, setters, reply waits |
| `src/bt/windows.rs`, `linux.rs`, `macos.rs` | One `Transport` per OS |
| `src/tray/` | The `Tray` trait and its three backends |
| `src/view.rs` | State to window properties |
| `src/app.rs` | Main thread glue: window life cycle, tray, dialogs |
| `src/photos.rs`, `src/raster.rs` | Photo loading and the drawn fallback shapes and tray icon |
| `src/preview.rs` | The `--preview` renderer |
| `ui/*.slint` | The window, compiled into the binary at build time |
| `assets/air7/` | realme's product photos for the four colours |
| `docs/screenshots/` | The images in this README |
| `DESIGN.md` | The design plan for the window |
| `APP_PROTOCOL.md` | Commands found in the realme Link app |
| `FINDINGS.md` | What the app and the firmware do behind the scenes |

## What it sends

The reads and the subscribe on connect, and the setters with the payloads realme Link uses. Nothing
else. Firmware update, calibration and the commands that unpair or delete things are left out on
purpose.

## How it talks to the buds

Control goes over a Bluetooth Classic RFCOMM channel with the vendor UUID
`0000079a-d102-11e1-9b23-00025b00a5a5`. The standard serial port channel (`0x1101`) is also there, but
it speaks a different format and ignores these frames.

A frame is `AA`, the LEB128 length of the rest, `00 00`, the command as u16 little endian, a sequence
byte, the payload length as u16 little endian, then the payload. A reply carries the same command with
bit `0x8000` set and a payload that starts with a status byte (`00` is success). The buds push `0x0204`
notifications for battery, wear, noise control, game mode and connected devices after the app
subscribes with `0x0205`.

| Command | Does |
| --- | --- |
| `0x0106` | Battery |
| `0x0109` | Wear status |
| `0x010C` / `0x0404` | Read / set noise control mode, cycle and strength |
| `0x010D` / `0x0403` | Read / set on-off switches (game mode, HD sound, dual connection, ...) |
| `0x0108` / `0x0401` | Read / set button actions |
| `0x010F` / `0x0406` | Read / set EQ preset |
| `0x0122` / `0x0418` | List / select custom EQs |
| `0x012C` / `0x041B` | Read / set Dynamic audio bands |
| `0x0110` / `0x0407` | Read / set Volume enhancer |
| `0x0112` | Remembered devices |
| `0x0400` | Find buds |

The full list of payloads is in `src/proto.rs` and `APP_PROTOCOL.md`.

The starting point was the OPPO protocol notes in Gadgetbridge. The rest came from the realme Link APK
and from capturing what the phone sends while tapping through the app.

## What we found along the way

Notes from taking realme Link 5.8.811 apart in a rooted Android emulator and unpacking the Air7
firmware. Details and code references are in `FINDINGS.md`.

### In the app

- realme Link encrypts its own API traffic (AES-GCM, with the key wrapped by ECIES) on top of HTTPS.
  Hooking two methods in `SecurityUtils` shows the plaintext.
- The Air7 gets no feature overrides from the server. The list bundled in the APK is all there is.
- Volume enhancer only shows up if the buds report the right region. The buds take the command
  either way, so Unlinked can send it regardless.
- Command `0x0129` returns live diagnostics (ANC depth, background noise, codec bitrate, signal
  strength, wind level). The app only shows it in internal builds.
- Tapping the Bluetooth address in Device details 10 times opens a hidden factory self-test for the
  touch panels, speakers, mics, ANC, in-ear sensors and antenna.
- The updater flashes any firmware file you drop into `realmeLink/dfuTest/` on the phone, as long as
  the file name matches.
- Spatial audio on the Air7 is processed on the buds, with no head tracking.

### What the app sends home

- HearID hearing test results, with your full audiogram and the buds' MAC address.
- The buds' MAC, model and firmware, plus your phone model and Android version, every time you
  bind a device. The account's device list even keeps the phone's battery level from that moment.
- Mic audio for the AI assistant and translate features, streamed over a websocket.
- Analytics on by default outside China: noise control changes, EQ use with your custom dB values,
  volume and every toggle. It can be turned off in the app settings.
- Your location from your IP, and a 60 KB catalogue of every realme device, before you even log in.

### In the firmware

- The India update server hands out 1.1.0.62. Buds on 1.1.0.66 are already newer than
  anything it offers.
- The chip is a Bestechnic BEST1306P, internal codename "Realme Haydn".
- HD sound is LHDC v5. LDAC appears in one leftover log line from the chip vendor's SDK and nowhere
  else.
- LE Audio code is in there but switched off. No Auracast.
- The firmware lists 81 commands. A group from `0x0800` to `0x0816` is never used by realme Link,
  and nobody knows yet what it does.
- `0x0F00` looks like a raw memory read and write tool. Unlinked will never send it.
- There are engineer, factory and QC modes, including one that writes permanent factory data.
- Smart ANC sorts your surroundings into nine kinds (quiet, very quiet, low, mid, strong, indoor,
  outdoor, plane, transport) and calls anything above 50 dB noisy.

## Not affiliated

Not made by or connected to realme or OPPO. The Air7 product photos are realme's. It changes settings on your own buds using the same
commands their app sends. Use it at your own risk.
