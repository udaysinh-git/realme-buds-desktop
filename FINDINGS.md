# What realme Link does behind the UI

Notes from realme Link 5.8.811.2814: the decompiled code, plus a run in the rooted MSI App Player with
Frida and mitmproxy. The app encrypts its API bodies with AES-GCM under a per-request key wrapped
by ECIES (`CryptInterceptor`). Hooking `SecurityUtils.f` and `SecurityUtils.d` gives the plaintext.
No account was created and nothing was sent to the buds. Code paths are under
`com/realme/` in the decompiled app.

## Useful for this app

- Official product images. The server config `rus_img_realme Buds Air7` lists PNGs on
  `r35.realme.net` for four colours (ids 3 green, 6 grey, 8 gold, 10 purple): case open with buds,
  case closed, each bud alone, a disconnected state and a "OneSpace" shot. Copies are in
  `assets/air7/` with `urls.json`.
- No server overrides for the Air7. `api/common/config/get` with `rus_realme Buds Air7` returns
  an empty result in region `in`, so the bundled `apk/rus/air7.json` is the full feature list. Only
  the Air 3, Air 3 Neo, Air 5 Pro and Wireless 2S get server overrides.
- Volume enhancer is region gated in the app. It only shows when the buds report region byte 3 in
  `0x0120`. Our app can send `0x0407` regardless.
- Live diagnostics. Command `0x0129` returns ANC depth, ambient noise, codec bitrate, RSSI and wind
  level. The app only shows it in internal builds (`HeadsetDevicePresenter.java:1385`). Untested.
- Spatial audio on the Air7 runs on the buds (switch 27, no head tracking). The phone-side
  spatializer path is only used when a model sets `usePhoneSpatialAudioFirst`, and the Air7 doesn't.
- Features the Air7 config leaves out but sibling configs have: use-time stats (`0x0128`, Air7 Pro,
  Air8, Air6), AI assistant and translate (Air7 Pro, Air8). Reading the `0x0100` capability bitmap
  shows whether the Air7 firmware accepts them.

## Firmware

- The update check is `POST iot-<region>-ota.realme.com/api/v3/ota/checkUpdate`. Sending the Air7's
  real version (1.1.0.66) gets no update. Sending an old version gets the newest file the India
  server offers: 1.1.0.62, "Fixed known issues", from a public CDN URL with an md5 and sha256. The
  buds already run something newer than what the server hands out.
- The image is 16 LZMA streams, about 2 MB unpacked. The chip is a Bestechnic BEST1306P. The codec
  strings cover SBC, AAC and LHDC v3/v5 with 96 kHz buffers. LDAC appears only in one log line, probably left over from the BES SDK. Copy in `ref/fw/`.
- Inside the image is a command table with 81 entries: 0x0100 to 0x0106, 0x0200 to 0x0206,
  0x0400 to 0x0429, 0x0F00 to 0x0F01, and a group 0x0800 to 0x0816 that realme Link never uses.
  The table can't be the whole story: reads like 0x010C, 0x010F and 0x012C are missing from it,
  yet the buds answered them in the phone capture. Handlers can't be named yet because the
  image has no load addresses.
- 0x0F00 looks like a memory read/write tool addressed by (module, offset, length). Never send it.
- Strings show an engineer mode (`!!!!!ENGINEER_MODE!!!!!`, RF signal tests), a factory/QC layer
  (`enter factory mode`, `qc_write_factory_data`, the `af_sale_diagnostic_*` tests behind the
  phone's hidden self-test) and BES's own over-the-air test channel (`TOTA_CONTROL`).
- Smart ANC sorts surroundings into quiet, very quiet, lower, middle, strong, indoor, outdoor, plane
  and transport, with a 50 dB ambient threshold.
- LE Audio code is present, but the strings say it's switched off (`warning! not support
  leaudio`). No Auracast. Internal codename `Realme Haydn`.

## Your account

- `api/v2/user/device/query` returns every device ever bound, with its MAC, firmware, the phone
  model and Android version it was bound from, and the phone's battery level at the time.

## Hidden in the phone app

- Factory self-test. The server config sets `sale_detect_click_count_left = 10` and
  `..._right = 0`. Tapping the Bluetooth address label in Device details 10 times within a short
  window opens `HeadsetDetectionActivity`, a test of touch, speaker, mic, ANC, in-ear sensing, case
  link and antenna (`headset/activity/detection/HeadsetDetectionEntranceHelper.java`,
  `DeviceDetailActivity.java:231`). Not tried.
- Local firmware flashing. Before asking the server, the updater looks in
  `<external files>/realmeLink/dfuTest/` for `realme Buds Air7&<id>&<version>.bin` or `.zip` and
  flashes it if the name matches (`iot/common/ota/OtaHelper.java:465`). The firmware URL itself only
  comes from `api/v3/ota/checkUpdate`, which needs a login and sends the buds' MAC.
- Virtual devices. With no account the home screen offers a virtual realme Watch 5 and Buds
  Air7 Pro to play with.

## What leaves the phone

- HearID results go to `iot-<region>-health.realme.com/api/auditory/upload` with the buds' MAC
  and the full audiogram.
- Binding posts the buds' MAC, model, firmware, phone model and OS to
  `api/user/device/connect/v2`.
- AI translate and assistant stream mic audio (Opus) to `wss://iot-<region>-ai.realme.com`.
- Analytics (HeyTap NearX Track) is on by default outside China. Events carry a SHA-256 of the
  user id (or ANDROID_ID), and log noise control use, EQ use with custom dB values, music volume and
  each toggle. It can be turned off in the app settings.
- At startup, before any login, the app calls `getByIp` for location, downloads the device
  catalogue (`api/v4/device/whitelist`, 60 KB of every realme device with minimum app versions)
  and the config bundles.
- The manifest asks for SMS, call log, contacts and background location. These serve watches and
  smart home devices. The headset code doesn't use them.
- Hardcoded third-party keys (NearX, Tuya, HeyTap account, Twitter, Facebook, Google Maps) sit in the
  various `BuildConfig` classes.
