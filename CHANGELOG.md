# Changelog

## 1.3.0

New panel, lower latency, fewer dropouts.

### Added

| Area | Content |
|---|---|
| Waveform | Live sound from the host and sound the device has played |
| Dropout alert | Button to raise the latency or the device buffer, depending on the cause |
| Exclusive mode | Shows why a device refused it |
| Downloads | `DeviceOut-1.3.0-vst3.zip` for manual installs, `SHA256SUMS.txt` |

### Changed

| Area | Content |
|---|---|
| Panel | Single page, settings at the top right. Drift, dropout totals and device period are hidden and still included in bug reports |
| Feedback | Written inside the panel |
| Target latency | Lowest available value by default |
| Device buffer | Default cut from 40 ms to 20 ms on most devices |
| Projects from 1.2.0 | Keep their latency and buffer, **Restore defaults** applies the new ones |
| Updater | Starts the installer directly, no copy in the temp folder, to reduce antivirus false positives (#1) |

### Fixed

- Short dropout at every start of playback
- Host pauses counted as dropouts
- Latency staying high after a host or device stall
- Up to 5 seconds of silence after a device was reconnected
- Sound staying on the old device after quick device changes
- Exclusive mode turning itself off right after being turned on
- Failed feedback not sent again until the next host launch
- Updater running as administrator when the host did
- Update and feedback logs growing without limit

### Updating from 1.2.0

Click **Install** in the panel and close the host when asked. This update shows no progress window, only a message when it is done.

Discord: https://discord.gg/u9n5E894wK
