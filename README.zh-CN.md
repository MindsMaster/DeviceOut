![DeviceOut](docs/images/hero-zh.png)

[![邮箱](https://img.shields.io/badge/%E9%82%AE%E7%AE%B1-an5w1r%40163.com-blue.svg)](mailto:an5w1r@163.com)
[![Discord](https://img.shields.io/badge/Discord-5865F2.svg?logo=discord&logoColor=white)](https://discord.invite.azuramc.cc)
[![QQ群](https://img.shields.io/badge/QQ%E7%BE%A4-1046048297-12B7F5.svg?logo=qq&logoColor=white)](https://qun.qq.com/universal-share/share?ac=1&authKey=QEsKQUh0Z2dhNgn2lQDrnRRGD0MALQvTfF3FPr5ZYOv8i/lKdNp8G6gjTgYrD/Rw&busi_data=eyJncm91cENvZGUiOiIxMDQ2MDQ4Mjk3IiwidG9rZW4iOiJRR3lINzRUTUt0U2M0bDRkeTRhTERCT0ZscFlsTUxBNm9TdjUwelYxZXN2dzdUWUlyWnY0Mi9oOHI3c2JBOEYrIiwidWluIjoiMTE3MzM0ODYxMCJ9&data=EuNu7PewjDdMH0GF2GuEOYyIXT8iT25RJajcGVD3qL5LXkiATxSyzB-gdxqgbbFkbRvkyzoiJQ_sJ8-tBfFbSuW4NYFdjzdIr5Z1E8reAiM&svctype=5&tempid=h5_group_info)

# DeviceOut

[English](README.md) | [中文](README.zh-CN.md)

Windows VST3 将 DAW 总线音频推送到系统播放设备

在使用声卡 ASIO 时，又想把宿主处理后的音频实时接到 Discord、OBS 这类软件。

ASIO 下宿主独占音频设备，该总线不会进入 Windows 音频会话，其它程序无法从系统侧监听。因此需要把这段音频送到回环播放设备（一般为 `CABLE Input`），再由这些软件从对应的录音设备（`CABLE Output`）接入。

## 系统

- Windows 10 / 11，64 位
- 支持 VST3 的宿主软件（如 Studio One、REAPER、Cubase 等）
- 要当虚拟麦需要回环驱动，推荐 [VB-Audio Cable](https://vb-audio.com/Cable/)

## 安装 VB-Cable

1. 打开 [https://vb-audio.com/Cable/](https://vb-audio.com/Cable/)
2. 下载免费的 **VB-CABLE Driver**
3. 解压后以管理员运行 `VBCABLE_Setup_x64.exe`
4. 如系统提示，重启一次

装好后 Windows 会多出两个设备：

- **CABLE Input**：播放设备
- **CABLE Output**：录音设备（给语音软件当麦克风）

自己有别的回环驱动也可以，不必非用 VB。

## 安装 DeviceOut

运行安装程序即可。装完重启宿主软件或重新扫描插件。

### 手动安装 .vst3

不想用安装程序，可以下载 `DeviceOut-<版本>-vst3.zip`：

1. 关闭宿主软件
2. 解压，把整个 `DeviceOut.vst3` 文件夹放进 `C:\Program Files\Common Files\VST3`。没有管理员权限就放进 `%LOCALAPPDATA%\Programs\Common\VST3`
3. 重新打开宿主软件，或重新扫描插件

两个位置只放一份。压缩包不带更新器，不会自动更新，新版本要到 [Releases](https://github.com/MindsMaster/DeviceOut/releases) 下载后覆盖。插件里的反馈按钮会改为打开 GitHub Issues。

### 核对文件哈希

从 1.2.1 起，每次发布都会附上 `SHA256SUMS.txt`。在下载目录打开 PowerShell：

```powershell
Get-FileHash .\DeviceOut-Setup-<版本>.exe -Algorithm SHA256
```

结果与 `SHA256SUMS.txt` 里对应的一行一致即可，不区分大小写。

## 用法

1. 把 DeviceOut 挂在轨道或总线上
2. 点面板左下角的设备名，选 `CABLE Input`
3. Discord / OBS / 其它语音软件的麦克风选 `CABLE Output`

![界面](docs/images/editor-zh.png)

灰色波形是宿主送来的声音，蓝色波形是输出设备已经放出的声音。最右边只有灰色的一段还没放出来，它的宽度就是延迟。

- **目标延迟**：从宿主到输出设备的延迟。默认跟随宿主缓冲和设备缓冲允许的最低值。拖动刻度尺或点数字输入后，就固定为你设的值。出现断流时调高
- **设备缓冲**：输出设备的缓冲大小
- **模式**：默认共享。独占会绕过 Windows 混音器，其它程序无法同时使用该设备
- **恢复默认值**：面板右下角的按钮

语言、检查更新、匿名统计和问题反馈都在右上角的设置里。
