<div align="center">

# Questcord-RS v0.1.0-beta

**Automatic Discord quests, right inside Sunbird.**

[![Join Discord](https://img.shields.io/badge/Join%20the%20Discord-5865F2?style=for-the-badge&logo=discord&logoColor=white)](https://discord.gg/z6EAqeK48p)
[![Repository](https://img.shields.io/badge/GitHub-QuestCord--RS-181717?style=for-the-badge&logo=github)](https://github.com/x0cc7/QuestCord-RS)

</div>

---

## Highlights

Questcord-RS is a lightweight Sunbird plugin that completes Discord quests for you: video, play and activity tasks, all while keeping your account safe and the queue under control.

| Feature | What it does |
| --- | --- |
| **Automatic quest completion** | Runs video, play and activity quests automatically, up to 2 video and 1 game/activity at a time. |
| **Live panel** | Real-time progress synced from Discord's own quest status events. |
| **Auto-claim** | Claims rewards the moment a quest completes. |
| **Auto-enroll** | Enrolls eligible quests with rate-limit backoff and skip persistence. |
| **Account isolation** | Separate queue and skipped list for every Discord account, safe on account switches. |
| **Captcha handling** | Pauses progress and falls back cleanly when a captcha is detected. |
| **Lean settings** | Auto-claim toggle, captcha provider and key, refresh controls, and a direct join button for our Discord. |

<div align="center">
  <img src="https://raw.githubusercontent.com/x0cc7/QuestCord-RS/main/.github/assets/live-panel.png" alt="Questcord-RS live panel" width="70%">
</div>

---

## Install

1. Download `questcord.wasm` from the assets below.
2. Open Discord → **Settings** → **Sunbird Settings** → **Plugins**.
3. Add the plugin from file, or paste the raw link below under **Install Plugin**.
4. Enable **Questcord**.

```text
https://github.com/x0cc7/QuestCord-RS/blob/main/questcord.wasm
```

> Requires Sunbird `2026.12.19.2012` or newer on Discord desktop.

---

## Verify

`questcord.wasm.sha256` is attached for integrity checking.

```powershell
Get-FileHash .\questcord.wasm -Algorithm SHA256
```

---

## Community

Questions, quest tips and release updates are in the **Lynq Systems Discord**.

[Join the Discord](https://discord.gg/z6EAqeK48p) · Open it from the plugin under **Settings → Questcord → Join our Discord**.

---

<div align="center">
  <p>Built by <a href="https://github.com/x0cc7"><strong>x0cc7</strong></a> · <a href="https://github.com/x0cc7/QuestCord-RS">QuestCord-RS</a></p>
  <p>Licensed under the GNU Affero General Public License v3.0.</p>
</div>
