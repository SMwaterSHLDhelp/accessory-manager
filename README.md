# Accessory Manager

A single-file Linux desktop utility for hardware that only ships Windows/macOS software. Accessory Manager detects unsupported accessories, talks to them over `hidraw` / `evdev`, and keeps per-device settings in `~/.config/accessory-manager/`.

The first plugins cover:

- **Logitech MX Master 4** (`logitech-mx-master-4`) — HID++ 2.0 over a Logi Bolt receiver (`046d:c548`) or Bluetooth (`046d:b042`), including haptics, SmartShift, HiRes/thumb wheels, DPI, button remapping, battery, and a live HID++ Feature Inspector.
- **SCUF Envision Pro Wireless** (`scuf-envision-pro`) — userspace `evdev` → `/dev/uinput` Xbox 360 pad bridge (`045e:028e`) with `EVIOCGRAB`, Swap A/B, deadzone, hotplug reconnect, and `SDL_GAMECONTROLLER_IGNORE_DEVICES`.

The app is packaged as one x86_64 `.AppImage`.

## Requirements

- Linux x86_64 with `hidraw`, `evdev`, and `uinput`
- Read/write access to the matching `/dev/hidraw*` nodes and `/dev/uinput`
- For the SCUF bridge: `sudo modprobe uinput`

## Install udev rules

Open **Linux permissions** in the app, copy or export `99-accessory-manager.rules`, then:

```bash
sudo cp 99-accessory-manager.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules
sudo udevadm trigger
sudo modprobe uinput
```

Unplug and reconnect the accessory after installing the rules.

## Run

```bash
chmod +x Accessory_Manager-*.AppImage
./Accessory_Manager-*.AppImage
```

Background / tray-ready mode:

```bash
./Accessory_Manager-*.AppImage --background
```

Profiles and live settings live in `~/.config/accessory-manager/`. Login autostart writes `~/.config/autostart/accessory-manager.desktop`.

## Build the AppImage locally

```bash
sudo apt-get install -y build-essential pkg-config curl file wget desktop-file-utils patchelf \
  libxkbcommon-dev libwayland-dev libx11-dev libxi-dev libxcursor-dev libxrandr-dev \
  libgl1-mesa-dev libgtk-3-dev libayatana-appindicator3-dev libudev-dev libxdo-dev

cargo test --locked --all-targets
./scripts/build-appimage.sh
```

The script runs the test suite, builds the release binary, bundles application libraries with linuxdeploy, strips host GLib/GL/X11/Wayland libraries so the AppImage uses the distro copies, and writes `dist/Accessory_Manager-<version>-x86_64.AppImage`.

CI (`.github/workflows/build-appimage.yml`) runs the same tests, uploads the AppImage as a workflow artifact, and attaches it to GitHub Releases for `v*` tags.

## MX Master 4 notes

HID++ 2.0 uses 7-byte short reports (`0x10`) and 20-byte long reports (`0x11`). Feature indices are **not** feature IDs: Accessory Manager queries `IRoot` (`0x0000`) and walks `IFeatureSet` (`0x0001`) on every attach.

When the mouse exposes them, the plugin drives:

| Feature | ID |
| --- | --- |
| Haptic feedback | `0x19B0` (alternate `0x0B4E`) |
| SmartShift / Enhanced | `0x2110` / `0x2111` |
| HiRes Wheel | `0x2121` |
| Thumb Wheel | `0x2150` |
| Adjustable DPI | `0x2201` |
| ReprogControlsV4 | `0x1B04` |
| Battery | `0x1000` / `0x1004` |

The **HID++ Feature Inspector** lists every discovered feature and can send diagnostic reads so undocumented MX Master 4 haptic IDs can be probed on real hardware.

## SCUF Envision Pro notes

Supported IDs:

- Wireless Receiver V2 `1b1c:3a08`
- Wired V2 `1b1c:3a05`
- V1 `2e95:434b`

The physical pad is grabbed so games do not see double input. The virtual device is a Microsoft Xbox 360 pad (`045e:028e`). Enable **SDL_GAMECONTROLLER_IGNORE_DEVICES** so Steam/SDL hide the original SCUF node.

Verified mapping:

- X `BTN_C`, Y `BTN_NORTH`
- LB/RB `BTN_WEST` / `BTN_Z`
- View/Menu `BTN_TL` / `BTN_TR`
- L3/R3 `BTN_TL2` / `BTN_TR2`
- Guide `BTN_SELECT`
- Right stick `ABS_Z` / `ABS_RZ`
- 10-bit triggers `ABS_RX` / `ABS_RY`
- D-pad hat axes

## Add a new accessory plugin

1. Create `src/plugins/my_device.rs` and implement `DevicePlugin` from `src/plugin.rs`:
   - `matches` — VID:PID and/or HID protocol
   - `attach` / `detach` — open `hidraw` or `evdev`
   - `status` / `refresh` — connection and battery
   - `settings_schema` / `apply_config` — persist through `AppConfig`
   - `start_worker` / `stop_worker` — optional background bridge
2. Register it in `src/plugins/mod.rs` (`builtin_registry`) and in `Runtime`.
3. Add a sidebar page in `src/ui.rs`.
4. Extend `src/permissions.rs` udev rules for the new VID:PID.
5. Add unit tests for packet framing, mapping, or profile fields.

Keep hardware I/O behind the plugin so the UI and profile store stay device-agnostic.

## License

MIT
