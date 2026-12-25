# Privacy Policy

[English](PRIVACY.md) | [中文](PRIVACY.zh-CN.md)

Effective 2026-12-25

This policy covers the DeviceOut plugin, its updater and the server that receives the data. An5w1r, the author of DeviceOut, is responsible for the data. Contact: [an5w1r@163.com](mailto:an5w1r@163.com).

## Summary

- Audio is processed on your computer only. It is never recorded or uploaded
- No account, no ads, no sale of data
- The installer version sends usage statistics by default. They can be turned off
- Feedback is uploaded only after you click send
- You can ask to see or delete your data
- The zip version has no updater and sends nothing to the DeviceOut server

## Data collected

### Usage statistics

Sent about every 5 minutes while the plugin runs in a host.

| Data | Purpose |
|---|---|
| Statistics ID, generated at random before the first report | Tell installs apart and count each one once |
| Plugin version | See which versions are in use |
| Windows version, processor architecture | Decide which systems to support |
| Regional format, time zone | Count languages and countries, decide on translations |
| Reporting interval | Work out how many installs are online |
| IP address, recorded by the server on connection | Limit request rates, look into abuse and duplicates |

Names, email addresses, computer names, project names and audio device names are not included. The statistics ID is stored together with the IP address, so this data is not fully anonymous. The country is derived from the time zone and regional format. IP addresses are not used for location.

To turn it off: **Settings** at the top right of the panel, **Anonymous usage stats**. Nothing is sent after that.

### Feedback

Uploaded when you click send in the panel.

| Data | Details |
|---|---|
| Message | Written by you |
| Contact | Optional |
| Feedback ID | Generated at random before the first feedback, different from the statistics ID |
| Plugin version, IP address | Stored with each item |
| Diagnostics, bug reports only | Windows version, processor, memory, host name and version, install path, output device name, audio engine state, end of the update and crash logs |

Paths such as `C:\Users\<name>` are replaced with `%USERPROFILE%` in the diagnostics. The output device name comes from Windows and may contain a name you gave it.

### Update checks

The installer version checks for updates when a host loads the plugin, at least 6 hours apart, and downloads a new version if there is one. **Check for updates** in the panel checks right away. The requests do not contain the statistics ID.

### Access logs

As with any website, the server records the IP address, time, requested address and client identifier of each request, to look into faults and abuse. The logs contain neither the statistics ID nor the feedback ID.

## Retention

| Data | Kept for |
|---|---|
| Individual statistics reports | About 30 days, then deleted automatically |
| Latest record of each install: statistics ID, first and last use, the data listed above, last IP address | Indefinitely, deleted on request |
| Daily usage counts, without IDs or IP addresses | Indefinitely |
| Feedback | Indefinitely, deleted on request |
| Server access logs | A new file starts at a set size, old files are kept for up to 90 more days |

## Sharing

The data is stored on a server rented by the author, and only the author can view it. It is not sold or passed to advertising or analytics services. Disclosure required by law is the exception.

GitHub, Discord, QQ and email providers process data under their own privacy policies. Anything posted in GitHub Issues is public.

## Access and deletion

Email [an5w1r@163.com](mailto:an5w1r@163.com), say whether you want to see, correct or delete your data, and include your ID. Requests are handled and answered within 30 days, free of charge.

The IDs are in these files. Paste a path into the File Explorer address bar to open it:

| ID | File |
|---|---|
| Statistics ID | `telemetry_id` in `%LOCALAPPDATA%\DeviceOut\ui.json` |
| Feedback ID | `%LOCALAPPDATA%\DeviceOut\feedback.id` |

- Turn off **Anonymous usage stats** before asking for deletion. Otherwise a new record is created the next time the plugin runs
- A ticket number (starting with `DO-`) is enough to delete that feedback item
- Without an ID there is no way to tell which data is yours
- Do not post an ID in a public issue
- Access logs contain no IDs, so they cannot be deleted by ID. They expire on their own
- Deletion cannot be undone. Daily usage counts contain no personal data and stay unchanged

Other rights under your local law are not affected, including the right to complain to a data protection authority.

## Data on your computer

Settings, IDs, logs and sent feedback are stored in `%LOCALAPPDATA%\DeviceOut`. They stay after uninstalling and are used again after a reinstall. Delete the folder if you no longer need them.

## Source code

The client and the server are both in this repository, so everything above can be checked:

| Topic | Code |
|---|---|
| Sending statistics | [`ping.rs`](crates/deviceout-updater/src/ping.rs) |
| Building diagnostics | [`diag.rs`](crates/deviceout-update/src/diag.rs), [`feedback.rs`](crates/deviceout-plugin/src/editor/feedback.rs) |
| Receiving and storing | [`api.rs`](tools/feedback-ingest/src/api.rs), [`store.rs`](tools/feedback-ingest/src/store.rs), [`index.rs`](tools/feedback-ingest/src/index.rs) |
| Deriving the country | [`geo.rs`](tools/feedback-ingest/src/geo.rs) |
| Deleting data | [`erase.rs`](tools/feedback-ingest/src/erase.rs) |

Whoever provides a modified version or a server of their own is responsible for it.

## Changes

Each change updates the effective date. Earlier versions are in the Git history of this file. Any new kind of data collected is also listed in the changelog.
