![DeviceOut](docs/images/hero-en.png)

[![Email](https://img.shields.io/badge/Email-an5w1r%40163.com-blue.svg)](mailto:an5w1r@163.com)
[![Discord](https://img.shields.io/badge/Discord-5865F2.svg?logo=discord&logoColor=white)](https://discord.invite.azuramc.cc)
[![QQ](https://img.shields.io/badge/QQ-1046048297-12B7F5.svg?logo=qq&logoColor=white)](https://qun.qq.com/universal-share/share?ac=1&authKey=QEsKQUh0Z2dhNgn2lQDrnRRGD0MALQvTfF3FPr5ZYOv8i/lKdNp8G6gjTgYrD/Rw&busi_data=eyJncm91cENvZGUiOiIxMDQ2MDQ4Mjk3IiwidG9rZW4iOiJRR3lINzRUTUt0U2M0bDRkeTRhTERCT0ZscFlsTUxBNm9TdjUwelYxZXN2dzdUWUlyWnY0Mi9oOHI3c2JBOEYrIiwidWluIjoiMTE3MzM0ODYxMCJ9&data=EuNu7PewjDdMH0GF2GuEOYyIXT8iT25RJajcGVD3qL5LXkiATxSyzB-gdxqgbbFkbRvkyzoiJQ_sJ8-tBfFbSuW4NYFdjzdIr5Z1E8reAiM&svctype=5&tempid=h5_group_info)

# DeviceOut

[English](README.md) | [中文](README.zh-CN.md)

Windows VST3. Push DAW bus audio to a system playback device.

When the interface is running ASIO, you may still want the host’s processed output in Discord, OBS, and similar apps.

Under ASIO the host opens the device exclusively. That bus never enters the Windows audio session, so other programs cannot monitor it from the system side. The workaround is to send this audio to a loopback playback device (usually `CABLE Input`) and have those apps take the matching capture device (`CABLE Output`).

## Requirements

- Windows 10 / 11, 64-bit
- A VST3 host (Studio One, REAPER, Cubase, and others)
- A loopback driver if you need a virtual mic. [VB-Audio Cable](https://vb-audio.com/Cable/) is recommended

## Install VB-Cable

1. Open [https://vb-audio.com/Cable/](https://vb-audio.com/Cable/)
2. Download the free **VB-CABLE Driver**
3. Unzip and run `VBCABLE_Setup_x64.exe` as administrator
4. Reboot if Windows asks

Windows then adds two devices:

- **CABLE Input** — playback
- **CABLE Output** — capture (the mic for voice apps)

Any other loopback driver works the same way. VB is not required.

## Install DeviceOut

Run the installer. Restart the host or rescan plugins.

### Install the .vst3 by hand

If you would rather not run an installer, download `DeviceOut-<version>-vst3.zip`:

1. Close the host
2. Unzip it and put the whole `DeviceOut.vst3` folder in `C:\Program Files\Common Files\VST3`. Without administrator rights, use `%LOCALAPPDATA%\Programs\Common\VST3`
3. Reopen the host or rescan plugins

Keep a copy in only one of the two places. The zip has no updater, so it does not update itself: get new versions from [Releases](https://github.com/MindsMaster/DeviceOut/releases) and replace the folder. The feedback buttons in the plugin open GitHub Issues instead.

### Check the file hash

Every release from 1.2.1 on includes `SHA256SUMS.txt`. Open PowerShell in the download folder:

```powershell
Get-FileHash .\DeviceOut-Setup-<version>.exe -Algorithm SHA256
```

The result should match the line for that file in `SHA256SUMS.txt`. Letter case does not matter.

## Usage

1. Insert DeviceOut on a track or the master
2. Click the device name at the bottom left of the panel and pick `CABLE Input`
3. In Discord / OBS / other voice apps, set the microphone to `CABLE Output`

![editor](docs/images/editor-en.png)

The grey wave is the sound from the host. The blue wave is the sound the output device has played. The grey-only stretch at the right end has not been played yet, and its width is the latency.

- **Target latency**: the delay from host to output device. It follows the lowest value your host and device buffers allow until you drag the ruler or click the number to type one. Raise it if you get dropouts
- **Device buffer**: the buffer size of the output device
- **Mode**: shared by default. Exclusive bypasses the Windows mixer, and other programs cannot use the device at the same time
- **Restore defaults**: the button at the bottom right of the panel

Language, updates, anonymous statistics and feedback are in the settings at the top right.
