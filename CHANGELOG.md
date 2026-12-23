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

### 中文

全新面板，延迟更低，断流更少。

#### 新增

| 项目 | 内容 |
|---|---|
| 波形 | 实时显示宿主送来的声音和设备已播放的声音 |
| 断流提示 | 按原因提供提高延迟或加大设备缓冲的按钮 |
| 独占模式 | 设备拒绝时显示原因 |
| 下载 | 手动安装用的 `DeviceOut-1.3.0-vst3.zip`，以及 `SHA256SUMS.txt` |

#### 变化

| 项目 | 内容 |
|---|---|
| 面板 | 改为单页，设置在右上角。漂移、断流次数和设备周期不再显示，提交问题时仍会附上 |
| 反馈 | 在面板内填写 |
| 目标延迟 | 默认取可用的最低值 |
| 设备缓冲 | 多数设备的默认值从 40 ms 降到 20 ms |
| 1.2.0 的工程 | 保留原有延迟和缓冲，点击**恢复默认值**换用新默认值 |
| 更新器 | 直接启动安装包，不再复制到临时目录，以减少杀毒软件误报（#1） |

#### 修复

- 每次开始播放时短暂断流
- 宿主暂停被算作断流
- 宿主或设备卡顿后延迟偏高
- 设备重新接上后最多 5 秒没有声音
- 快速切换设备后声音留在旧设备
- 独占模式打开后自动关闭
- 发送失败的反馈到下次打开宿主才重发
- 宿主以管理员身份运行时，更新器也以管理员身份运行
- 更新和反馈日志无限增长

#### 从 1.2.0 更新

点击面板中的**安装**，按提示关闭宿主。本次更新没有进度窗口，完成后会提示。
