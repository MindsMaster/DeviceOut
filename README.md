<div align="center">

<img src="docs/images/hero-en.png" alt="DeviceOut">

# DeviceOut

VST3 plugin that sends DAW audio to a Windows playback device

[![Download](https://img.shields.io/badge/Download-e8590c?style=for-the-badge)](https://github.com/MindsMaster/DeviceOut/releases/latest)

[![VST3](https://img.shields.io/badge/plugin-VST3-e8590c.svg)](#panel)
[![Windows](https://img.shields.io/badge/Windows-10%20%C2%B7%2011%20x64-1f6feb.svg)](#requirements)
[![Release](https://img.shields.io/github/v/release/MindsMaster/DeviceOut.svg?label=release&color=2da44e)](https://github.com/MindsMaster/DeviceOut/releases)
[![License](https://img.shields.io/badge/license-MIT-1b7c83.svg)](#license)

[![Email](https://img.shields.io/badge/Email-an5w1r%40163.com-0078d4.svg?logo=maildotru&logoColor=white)](mailto:an5w1r@163.com)
[![Discord](https://img.shields.io/badge/Discord-5865F2.svg?logo=discord&logoColor=white)](https://discord.invite.azuramc.cc)
[![QQ](https://img.shields.io/badge/QQ-1046048297-12B7F5.svg?logo=qq&logoColor=white)](https://qun.qq.com/universal-share/share?ac=1&authKey=QEsKQUh0Z2dhNgn2lQDrnRRGD0MALQvTfF3FPr5ZYOv8i/lKdNp8G6gjTgYrD/Rw&busi_data=eyJncm91cENvZGUiOiIxMDQ2MDQ4Mjk3IiwidG9rZW4iOiJRR3lINzRUTUt0U2M0bDRkeTRhTERCT0ZscFlsTUxBNm9TdjUwelYxZXN2dzdUWUlyWnY0Mi9oOHI3c2JBOEYrIiwidWluIjoiMTE3MzM0ODYxMCJ9&data=EuNu7PewjDdMH0GF2GuEOYyIXT8iT25RJajcGVD3qL5LXkiATxSyzB-gdxqgbbFkbRvkyzoiJQ_sJ8-tBfFbSuW4NYFdjzdIr5Z1E8reAiM&svctype=5&tempid=h5_group_info)

[English](README.md) | [中文](README.zh-CN.md)

</div>

DeviceOut sends a track or bus to a chosen Windows playback device. ASIO audio never enters the Windows audio session, so apps such as Discord and OBS cannot capture it. DeviceOut can send it to a virtual cable for them to record.

## Downloads

Files are on [Releases](https://github.com/MindsMaster/DeviceOut/releases). Restart the host or rescan plugins after installing.

| File | Content | Install |
|---|---|---|
| `DeviceOut-Setup-<version>.exe` | Plugin and updater | Run |
| `DeviceOut-<version>-vst3.zip` | Plugin only | Close the host, extract into a VST3 folder |
| `SHA256SUMS.txt` | SHA-256 of the files above | `Get-FileHash <file>` |

The last two files are available from 1.3.0 on.

| VST3 folder | Access |
|---|---|
| `C:\Program Files\Common Files\VST3` | Administrator |
| `%LOCALAPPDATA%\Programs\Common\VST3` | Standard user |

`DeviceOut.vst3` is a folder and goes in whole, in one of the two places only. The zip version does not update itself, and its feedback buttons open GitHub Issues.

## Requirements

| Item | Requirement |
|---|---|
| System | Windows 10 / 11, 64-bit |
| Host | VST3 support, such as Studio One, REAPER and Cubase |
| Virtual cable | Needed for other apps to record the audio, [VB-CABLE](https://vb-audio.com/Cable/) recommended |

## Usage

1. Install VB-CABLE: extract it, run `VBCABLE_Setup_x64.exe` as administrator, reboot if asked
2. Insert DeviceOut on a track or bus
3. Click the device name at the bottom left of the panel and select `CABLE Input`
4. In Discord, OBS and other apps, select `CABLE Output` as the microphone

Other virtual cables work the same way.

## Panel

![DeviceOut panel](docs/images/editor-en.png)

| Item | Description |
|---|---|
| Grey wave | Sound from the host |
| Blue wave | Sound the device has played |
| Grey only, at the right end | Sound not played yet, its width is the latency |
| Target latency | Delay from host to device, the lowest available by default. Drag the ruler or click the number to change it, raise it on dropouts |
| Device buffer | Buffer size of the output device |
| Mode | Shared by default. Exclusive bypasses the Windows mixer, and other programs cannot use the device at the same time |
| Restore defaults | Button at the bottom right, resets the three settings above |
| Settings | Button at the top right, with language, updates, anonymous statistics and feedback |

## Privacy

Audio is never uploaded. The installer version sends usage statistics by default, and they can be turned off in the settings. The [privacy policy](PRIVACY.md) lists what is collected, how long it is kept and how to have it deleted.

## License

[MIT](LICENSE)
