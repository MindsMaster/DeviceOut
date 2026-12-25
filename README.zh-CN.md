<div align="center">

<img src="docs/images/hero-zh.png" alt="DeviceOut">

# DeviceOut

把 DAW 音频送到 Windows 播放设备的 VST3 插件

[![下载](https://img.shields.io/badge/%E4%B8%8B%E8%BD%BD-e8590c?style=for-the-badge)](https://github.com/MindsMaster/DeviceOut/releases/latest)

[![VST3](https://img.shields.io/badge/plugin-VST3-e8590c.svg)](#面板)
[![Windows](https://img.shields.io/badge/Windows-10%20%C2%B7%2011%20x64-1f6feb.svg)](#系统要求)
[![Release](https://img.shields.io/github/v/release/MindsMaster/DeviceOut.svg?label=release&color=2da44e)](https://github.com/MindsMaster/DeviceOut/releases)
[![License](https://img.shields.io/badge/license-MIT-1b7c83.svg)](#许可)

[![Email](https://img.shields.io/badge/Email-an5w1r%40163.com-0078d4.svg?logo=maildotru&logoColor=white)](mailto:an5w1r@163.com)
[![Discord](https://img.shields.io/badge/Discord-5865F2.svg?logo=discord&logoColor=white)](https://discord.invite.azuramc.cc)
[![QQ](https://img.shields.io/badge/QQ-1046048297-12B7F5.svg?logo=qq&logoColor=white)](https://qun.qq.com/universal-share/share?ac=1&authKey=QEsKQUh0Z2dhNgn2lQDrnRRGD0MALQvTfF3FPr5ZYOv8i/lKdNp8G6gjTgYrD/Rw&busi_data=eyJncm91cENvZGUiOiIxMDQ2MDQ4Mjk3IiwidG9rZW4iOiJRR3lINzRUTUt0U2M0bDRkeTRhTERCT0ZscFlsTUxBNm9TdjUwelYxZXN2dzdUWUlyWnY0Mi9oOHI3c2JBOEYrIiwidWluIjoiMTE3MzM0ODYxMCJ9&data=EuNu7PewjDdMH0GF2GuEOYyIXT8iT25RJajcGVD3qL5LXkiATxSyzB-gdxqgbbFkbRvkyzoiJQ_sJ8-tBfFbSuW4NYFdjzdIr5Z1E8reAiM&svctype=5&tempid=h5_group_info)

[English](README.md) | [中文](README.zh-CN.md)

</div>

DeviceOut 把轨道或总线的声音输出到指定的 Windows 播放设备。ASIO 的声音不经过 Windows 音频会话，Discord、OBS 等软件采集不到，可由 DeviceOut 送到虚拟声卡供其录音。

## 下载

从 [Releases](https://github.com/MindsMaster/DeviceOut/releases) 下载。安装后重启宿主或重新扫描插件。

| 文件 | 内容 | 安装 |
|---|---|---|
| `DeviceOut-Setup-<版本>.exe` | 插件和更新器 | 运行 |
| `DeviceOut-<版本>-vst3.zip` | 仅插件 | 关闭宿主，解压到 VST3 目录 |
| `SHA256SUMS.txt` | 以上文件的 SHA-256 | `Get-FileHash <文件>` |

后两个文件从 1.3.0 起提供。

| VST3 目录 | 权限 |
|---|---|
| `C:\Program Files\Common Files\VST3` | 管理员 |
| `%LOCALAPPDATA%\Programs\Common\VST3` | 普通用户 |

`DeviceOut.vst3` 是文件夹，需整个放入，两个目录只保留一份。zip 版不会自动更新，反馈按钮打开 GitHub Issues。

## 系统要求

| 项目 | 要求 |
|---|---|
| 系统 | Windows 10 / 11，64 位 |
| 宿主 | 支持 VST3，如 Studio One、REAPER、Cubase |
| 虚拟声卡 | 供其他软件录音时需要，推荐 [VB-CABLE](https://vb-audio.com/Cable/) |

## 用法

1. 安装 VB-CABLE：解压后以管理员身份运行 `VBCABLE_Setup_x64.exe`，按提示重启
2. 在轨道或总线上插入 DeviceOut
3. 点击面板左下角的设备名，选择 `CABLE Input`
4. 在 Discord、OBS 等软件中，麦克风选择 `CABLE Output`

其他虚拟声卡用法相同。

## 面板

![DeviceOut 面板](docs/images/editor-zh.png)

| 项目 | 说明 |
|---|---|
| 灰色波形 | 宿主送来的声音 |
| 蓝色波形 | 设备已播放的声音 |
| 右端仅灰色的部分 | 尚未播放的声音，宽度即延迟 |
| 目标延迟 | 宿主到设备的延迟，默认取可用的最低值。拖动刻度尺或点击数字修改，断流时调高 |
| 设备缓冲 | 输出设备的缓冲大小 |
| 模式 | 默认共享。独占绕过 Windows 混音器，其他程序无法同时使用该设备 |
| 恢复默认值 | 右下角按钮，重置以上三项 |
| 设置 | 右上角按钮，包含语言、更新、匿名统计和反馈 |

## 隐私

声音不会上传。安装版默认发送使用统计，可在设置中关闭。收集的内容、保存时间和删除方法见[隐私政策](PRIVACY.zh-CN.md)。

## 许可

[MIT](LICENSE)
