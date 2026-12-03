# realme Link earbud protocol (static analysis)

Source: realme Link 5.8.811.2814 (versionCode 530214), installed in the Pie64 emulator through Aurora and pulled to `apk/`. The phone copy in `apk/phone/` has byte-identical dex files, so everything below applies to it. Decompiled with jadx 1.5.7 (the sources are not in this repo). Nothing here was sent to the buds; values marked "unverified" come from code paths only.

## Where the code lives

All paths are under `com/realme/iot/headset/` in the decompiled app.

| What | File |
|---|---|
| Command ids (obfuscated constants) | `tl/protocol/packet/Protocol.java` |
| Set commands (0x04xx) | `tl/protocol/commands/SetCommandManager.java` |
| Get commands (0x01xx) and response parsing | `tl/protocol/commands/PollCommandManager.java`, `CommandUtil.java` |
| Event subscription and 0x0204 events | `tl/protocol/commands/NotificationCommandManager.java` |
| Device-initiated requests (0x05xx) | `tl/protocol/commands/RequestCommandManager.java` |
| Debug/log (0x0Fxx) | `tl/protocol/commands/DebugCommandManager.java` |
| OTA (0x03xx) | `tl/protocol/upgrade/vendor/UpgradeStateMachine.java` |
| Frame wrapper (0xAA preamble) | `tl/internal/message/wrapper/OPPOv1Wrapper.java` |
| Packet body (cmd, seq, len) | `tl/protocol/packet/Packet.java` |
| UI setting to command mapping | `tl/TLHeadsetConnectionImp.java` (`J3` = push setting, `x` = query setting, `handleMessage` = parsed replies) |
| Key function encoding | `tl/ParamsConverter.java` (`r`, `A`), `utils/ItemFactory.java` (`e`, `f`, `i`) |
| RFCOMM UUID `0000079A-D102-11E1-9B23-00025B00A5A5` | `tl/internal/connect/common/BaseBRDevice.java` |

The Air7 per-model config ships in the APK as `assets/headsetRusConfig/dn4PRxdiX3hnEQdmbRkdQE5cEEFkWAEA` (file names are base64+XOR with key `#*8&@45***453$`, contents are plain JSON). Decoded copy: `apk/rus/air7.json`. It says: `sdkVendor VENDOR_TL`, modelId `064812`, standard noise/switch/notify protocols, and lists the UI features the app shows for the Air7 (see "Air7 feature list" below).

## Framing (matches Gadgetbridge)

`AA`, length, `00 00`, then the packet body: cmd u16 LE, seq u8, payload length u16 LE, payload. Responses use `cmd | 0x8000`. All multi-byte integers the app builds are little endian unless noted. Set replies (`0x84xx`) carry `[status]`, 0 = OK. Get replies (`0x81xx`) start with a status byte, then data.

## Capability bitmap (0x0100)

Before sending most commands the app checks a per-device capability set. Request `0x0100` (no payload), reply `[status, bitmap...]`. Bit `n` (LSB first in each byte, byte 0 first) enables group `n`:

| Bit | Commands enabled | Bit | Commands enabled |
|---|---|---|---|
| 0 | 0x0105 firmware | 20 | (none) |
| 1 | 0x0106 battery | 21 | (none) |
| 2 | 0x0107 OTA capability | 22 | 0x0205 register multi notify |
| 3 | 0x0108 / 0x0401 keys | 23 | 0x0F00 debug |
| 4 | 0x0109 earbud status | 24 | (none) |
| 5 | 0x0400 find buds | 25 | 0x0118 / 0x0411 HearID restore data |
| 6 | 0x0402 (unused by app) | 26 | 0x011A / 0x0412 personalized ANC |
| 7 | 0x010D / 0x0403 switches | 27, 28 | (none) |
| 8 | 0x010C / 0x0404 ANC | 29 | 0x0112 / 0x040B multipoint |
| 9 | 0x0405 fit test | 30 | 0x011E, 0x011F, 0x0415 ear scan |
| 10 | 0x0406 / 0x010F EQ preset | 32 | 0x0120 language |
| 11 | 0x0110 / 0x0407 volume boost | 34 | 0x0122 / 0x0418 custom EQ |
| 13 | 0x0408 (unused by app) | 38 | 0x0124 / 0x041B bass engine |
| 14 | 0x0409 (unused by app) | 43 | 0x041E spatial audio type |
| 15 | 0x040A / 0x0111 auto power off | 46 | 0x0128 use time, 0x050E |
| 19 | 0x040E, 0x040D, 0x0115, 0x0116 HearID / detection | 54 | 0x012C multi bass engine |
| | | 58 | 0x0131 / 0x0428 AI state |
| | | 60 | 0x042C mic state |

Commands 0x0100-0x0104, 0x010B and 0x0F00 are always allowed. Reading 0x0100 from the Air7 is the quickest way to learn which of the commands below it actually accepts.

## Get commands (phone to buds, 0x01xx)

| Cmd | Payload | Reply data (after status byte) | Notes |
|---|---|---|---|
| 0x0100 | none | capability bitmap | see above |
| 0x0101 | `00 02` (u16 512) | MTU | |
| 0x0102 | `9A 07` (u16 0x079A) | vendor id | |
| 0x0103 | none | product id | |
| 0x0104 | ASCII `0.0.1` style version | protocol version | |
| 0x0105 | none | firmware version | known |
| 0x0106 | none | battery | known |
| 0x0107 | none | OTA/upgrade capability | |
| 0x0108 | `[n, function codes...]`; app sends `0E 01 03 04 05 06 0B 0C 08 0D 11 1F 1A 1B 00` | key config list, 4 bytes each (see keys) | Gadgetbridge sends `02 03 01`; both work as a list of function codes the phone understands |
| 0x0109 | none | `[n, (side, flags)*n]` | see in-ear detection |
| 0x010B | none | colour id / device variant | |
| 0x010C | `01 01` mode, `02 01` cycle | `[action, type, value]` | ANC, see below |
| 0x010D | `[n, feature ids...]` | `[n, (id, value)...]` | switch features, see table |
| 0x010F | none | `[eqId]` | current preset, see EQ |
| 0x0110 | none | `[0/1]` | volume boost |
| 0x0111 | none | `[value]` | auto power off |
| 0x0112 | none | multipoint device list | known |
| 0x0115 / 0x0116 | none | HearID enhancement data / filter | |
| 0x0118 | none | HearID restore data | |
| 0x011A | none | personalized ANC result exists | |
| 0x011E / 0x011F | ear scan data / filter | | |
| 0x0120 | none | `[language]` | voice prompt language |
| 0x0122 | none | custom EQ list | see EQ |
| 0x0124 | none | `[min, max, current, (type)]` | bass engine |
| 0x0128 | none | use time list | |
| 0x0129 | `[n, ids...]` | `[n, (id u8, value u32 LE)*n]` | read-only diagnostics, see below |
| 0x012A | `[featureId]` | `[id, value u32 LE]` | feature self-test (detect) |
| 0x012C | none | `[n, bass engine entries]` | |
| 0x0131 | none | `[status, type]` | AI/translation state |

## Set commands (phone to buds, 0x04xx)

| Cmd | Payload | Meaning |
|---|---|---|
| 0x0400 | `[01]` start, `[00]` stop | find buds (ring). No per-side or tone parameter in the app |
| 0x0401 | `[n, (side, button, action, function)*n]` | key/touch functions, see keys |
| 0x0403 | `[featureId, 01/00]` | switch features, see table |
| 0x0404 | `[01, 01, value]` mode; `[02, 01 or 02, mask]` cycle | ANC, see below |
| 0x0405 | `[01]` start, `[00]` stop | ear tip fit test (compactness). Result comes as event 04 |
| 0x0406 | `[presetId]` | EQ preset, see EQ |
| 0x0407 | `[01/00]` | volume boost ("sound enhance", setting 10). Air7 config shows it for region 3 only |
| 0x040A | `[value]` | auto power off time (not in Air7 config) |
| 0x040B | `[01, mac reversed (6 bytes, LSB first), action]` | multipoint: action 0 disconnect, 1 connect, 2 delete |
| 0x040D | `[2, 0/1]` hearing detection; `[4, 0/1, uniqueId u32 BE]` ear scan; `[3, a, b]` | detection process control |
| 0x040E | HearID detection/enhancement steps (`[3, 1, data3]` applies a HearID profile) | |
| 0x0411 | `[n, restore entries]` | writes HearID restore data |
| 0x0412 | `[1/2/3]` | personalized ANC action |
| 0x0415 | ear scan data upload | |
| 0x0418 | custom EQ, see EQ | |
| 0x041B | `[min, max, current, (type)]` | bass engine level (Air7 "dynamic sound" slider) |
| 0x041E | `[01/00]` | spatial audio type: 1 = let the phone's spatial audio take priority. Sent automatically at connect |
| 0x0428 | `[status, type]` | AI/translation app state |
| 0x042C | `[01/00]` | headset mic state for the AI feature |

0x0402, 0x0408 and 0x0409 exist in the capability table but nothing in this app sends them.

## Switch features (0x0403 set, 0x010D get)

Set is `[id, 01 on / 00 off]`. Get request is `[count, id, id, ...]`; the app polls `07 06 04 05 0B 08 11 13 18 09 1A 0C 1D 1B 36 26`.

| Id | Hex | Feature | App setting type | On Air7 UI |
|---|---|---|---|---|
| 4 | 0x04 | in-ear detection / smart play-pause (wear detect) | 11 | yes (ITEM_SMART_PLAY_PAUSE) |
| 5 | 0x05 | power saving mode | 17 | no |
| 6 | 0x06 | game mode (low latency) | 3 | yes |
| 7 | 0x07 | party mode | 12 | no |
| 8 | 0x08 | auto answer calls | 16 | yes |
| 9 | 0x09 | vocal enhancement ("strengthen voice", transparency speech boost) | 33 | yes |
| 11 | 0x0B | HearID / personalized hearing on | 19 | no |
| 12 | 0x0C | personalized ANC on | 29 | no |
| 17 | 0x11 | dual-device connection (multipoint) | 20 | yes |
| 19 | 0x13 | AI mic state (read only in the app) | | |
| 24 | 0x18 | high quality / Hi-Res codec (LDAC) | 31 | yes (ITEM_HI_RES_MODE) |
| 26 | 0x1A | wind noise reduction | 22 | yes |
| 27 | 0x1B | 3D sound effect (spatial audio) | 38 | yes |
| 29 | 0x1D | dynamic bass ("dynamic sound mode" switch) | 36 | yes (ITEM_DYNAMIC_SOUND_EFFECT) |
| 38 | 0x26 | find phone allowed | 42 | yes |
| 54 | 0x36 | virtual bass | 46 | no |

The app treats spatial audio as conflicting with Hi-Res (24) and virtual bass (54) on some models; it re-reads those after toggling 27. There is no separate LHDC switch: the codec toggle is id 24 for every model, and the status diagnostics label it "LDAC bitrate".

## ANC (0x0404 set, 0x010C get)

Mode: `[01, 01, value]`. Wire values:

| Wire | Meaning | Air7 item |
|---|---|---|
| 0x01 | off | ITEM_NOISE_CLOSE |
| 0x02 | transparency | ITEM_NOISE_TRANSPARENT |
| 0x04 | ANC light | ITEM_LIGHT_REDUCTION |
| 0x08 | ANC deep (max); also what plain "ANC on" sends | ITEM_DEEP_REDUCTION |
| 0x10 | ANC medium | ITEM_MEDIUM_REDUCTION |
| 0x20 | ANC smart (adaptive) | ITEM_SMART_REDUCTION |

So Gadgetbridge's "low 04, high 08, normal 10, dynamic 20" are light, deep, medium and smart. The Air7 config offers all four levels, so no Air7-specific values.

Cycle (which modes the long-press toggles through): `[02, X, mask]`, where X is `01` for models with the standard noise protocol (the Air7 is one) and `02` otherwise. Mask bits: 0x01 off, 0x02 transparency, 0x08 ANC. App options: 0x0B all three, 0x03 off+transparency, 0x0A transparency+ANC, 0x09 off+ANC.

Reply/event layout: `[action, type, value]`. action 1 = mode, 2 = cycle, 4 = the level currently applied by smart ANC (shown as setting 39).

## Equalizer

Presets, `0x0406 [id]`, current id via 0x010F:

| Wire id | Name in app |
|---|---|
| 0 | Pure Raw / Balanced |
| 1 | Deep Bass ("Dynamic" on some models) |
| 2 | Pure Voice / Bright |
| 3 | Pure Bass |

Custom EQ, `0x0418`:

`[action, min, max, eqId, nameLen, name UTF-8..., bandCount, (freq u16 LE, gain s8)*bandCount]`

- action 1 = add, 2 = modify (the app also uses this to select a custom EQ), 3 = delete. Action 5 makes the app send five zero bytes instead (purpose unclear).
- The app's custom EQ uses 6 bands at 62, 250, 1000, 4000, 8000, 16000 Hz, gain range -6 to +6 dB, so min = 0xFA, max = 0x06.
- 0x0122 returns `[status, n, entries]`, each entry `isSelected u8, min s8, max s8, eqId u8, nameLen u8, name, bandCount u8, (freq u16 LE, gain s8)*n`.
- The buds push the custom EQ list unprompted with 0x0506 and the active preset with 0x0504.

Bass engine (Air7 "dynamic sound" slider): 0x041B `[min, max, current, type]` (type optional), read with 0x0124, pushed by the buds as 0x0508. Turn the effect on or off with switch 29.

## Keys / touch (0x0401 set, 0x0108 get)

Each entry is 4 bytes: `side, button, action, function`. Gadgetbridge reads bytes 2-3 as one u16 "type", so its 0x0201 is button 1 + action 2, and the 0x0601 seen on the Air7 is button 1 + action 6 (long press 3 s).

- side: 1 left, 2 right, 4 both earbuds (the "press both" group)
- button: 1 touch area; 4 is used for the noise-control key group on some models
- action: 1 single tap, 2 double tap, 3 triple tap, 4 long press 1 s, 5 long press 2 s, 6 long press 3 s
- function:

| Code | Function |
|---|---|
| 0x00 | off |
| 0x01 | play/pause |
| 0x03 | voice assistant (used when the app's `FeatureOption` flag is set) |
| 0x04 | voice assistant (realme default) |
| 0x05 | previous track |
| 0x06 | next track |
| 0x08 | noise control (cycle) |
| 0x0B | volume up |
| 0x0C | volume down |
| 0x0D | switch connected device |
| 0x11 | game mode |
| 0x1A | AI translate, conversation |
| 0x1B | AI translate, live |
| 0x1F | AI assistant |

Air7 options per the config: double tap {play/pause, next, assistant, off}; triple tap {previous, next, vol+, vol-, assistant, game mode, off}; long press 1 s {noise control, assistant, game mode, off}, with the noise cycle limited to ANC, off and transparency. Both earbuds expose the same lists. Nothing in the config makes action 6 configurable, so the Air7's 0x0601 entry is probably fixed in firmware (unverified).

## In-ear detection and earbud status

Toggle: switch 4. Status: 0x0109 reply and event 02 carry `[n, (side, flags)*n]`, side 1 left, 2 right, 3 case. Flags: bit0 = 0 means in case, bit1 = 1 means in ear, bit2 = 0 means lid closed.

## Notifications (0x02xx) and events (0x0204)

- 0x0200: get supported events, reply `[status, n, eventIds...]`
- 0x0201 `[event]`: register one; 0x0205 `[n, events...]`: register many (the Air7 config uses this); 0x0203: cancel
- 0x0204 events, first byte is the event id:

| Event | Content |
|---|---|
| 0x01 | battery |
| 0x02 | earbud wear/case status (above) |
| 0x03 | ANC change `[action, type, value]` |
| 0x04 | fit test result per side (raw values 0, 1, 3, 4, 5) |
| 0x05 | game mode changed `[.., value]` |
| 0x06 | multipoint connection change |
| 0x07 | party mode changed |
| 0x08 | HearID / hearing protection status |
| 0x0B | personalized ANC result |
| 0x0E | ear scan result |
| 0x0F | public event: u16 flags; flag 0x08 = volume boost now `[0/1]`, flag 0x02 = AI state |
| 0xF1 | user interaction event (button presses etc.) |

## Requests from the buds (0x05xx)

| Cmd | Meaning | App reply |
|---|---|---|
| 0x0500 | buds ask for the time | `[00, unix seconds u32 LE]` |
| 0x0502 | find phone: `[05]` start ringing, `[06]` stop | |
| 0x0503 | switch feature changed on the buds | |
| 0x0504 | EQ preset changed | |
| 0x0506 | custom EQ list | |
| 0x0508 | bass engine value | |
| 0x050E | use time | |
| 0x0516 | one-shot audio data (AI mic) | |

## Status diagnostics (0x0129, read only)

Ids 1-10 are all enabled in the Air7 config. Values are u32 LE.

| Id | Shown as |
|---|---|
| 1 | smart ANC depth |
| 2 | ambient noise level |
| 3 | ear canal adaptive parameter group |
| 4 | leak adaptive detection |
| 5 | wind noise level |
| 6 | LDAC bitrate |
| 7 | leakage detection (hearing) |
| 8 | RSSI left/right |
| 9 | wind noise detection left/right |
| 10 | feedback mic |

## Air7 feature list (from the bundled config)

ANC modes on/off/transparency with smart, deep, medium and light levels; vocal enhancement; wind noise; dynamic sound (switch 29 + bass engine); sound effect / EQ screen; Hi-Res mode; volume boost (region 3 only); 3D sound effect; Dolby Atmos and O-Reality (phone-side ColorOS effects, no buds command); dual-device connection; game mode; fit test; white noise (played by the phone); key settings; smart play-pause; auto answer; take photo; find buds; find phone; personalized theme. Self-test items: tws_pair, touch, horn, microphone, noisereduction, in_out_of_ears, box_communication, antenna. The server can push a newer config over this one.

## Commands to avoid

| Cmd | Why |
|---|---|
| 0x0300-0x0308 (replies 0x8300-0x8308) | OTA firmware upgrade state machine. 0x0107 only reads capability and is safe |
| 0x0F00 `[module, level, x]` | switches firmware debug logging; device answers with 0x0F01/0x0F02 log dumps |
| 0x040B action 2 | deletes a paired phone from the buds' multipoint list (unpair) |
| 0x0418 action 3 | deletes a custom EQ |
| 0x0411, 0x040E, 0x0412, 0x0415 | overwrite HearID / personalized ANC calibration data |
| 0x0402, 0x0408, 0x0409 | ids exist but the app never sends them, so the payload and effect are unknown |

The app has no factory reset or unpair-all command; I found no "reset" or "factory" path in the TL protocol code.
