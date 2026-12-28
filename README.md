<div align="center">

<img src=".github/assets/banner.svg" alt="QuestCord-RS banner" width="100%">

</div>

> [!WARNING]
> **Auto claim is experimental and disabled by default.**
> Turn it on from the live panel if you want to test it. Captcha providers are implemented and solving works, but Discord still rejects the claim request afterward in most cases for reasons that are not fully clear yet. Treat auto claim as a testing feature until that claim flow is fixed.

<div align="center">

<h3>Automatic Discord quests, right inside Sunbird.</h3>

<p>
  <a href="LICENSE"><img alt="License" src="https://img.shields.io/badge/license-AGPL--3.0-5865f2?style=for-the-badge"></a>
  <img alt="Version" src="https://img.shields.io/badge/version-0.1.0--beta-7c8cff?style=for-the-badge">
  <img alt="Rust" src="https://img.shields.io/badge/built%20with-Rust-000000?style=for-the-badge&logo=rust&logoColor=white">
  <img alt="Sunbird" src="https://img.shields.io/badge/Sunbird-plugin-2b2d31?style=for-the-badge">
</p>

---

QuestCord-RS is a lightweight Sunbird plugin that runs Discord quests for you.
It enrolls quests, handles video, game, and activity tasks from a queue, and
claims rewards automatically. The whole plugin is written in Rust and ships as a
single `.wasm` file.

---

<h2><img src="https://raw.githubusercontent.com/microsoft/fluentui-emoji/main/assets/Sparkles/3D/sparkles_3d.png" width="28" alt="Sparkles"> Features</h2>

<table>
  <tr>
    <td><strong>Queue engine</strong></td>
    <td>Picks the next quest, respects concurrency, and resumes after a restart.</td>
  </tr>
  <tr>
    <td><strong>Video, play and activity</strong></td>
    <td>All three runners built in, with heartbeats and progress tracking.</td>
  </tr>
  <tr>
    <td><strong>Auto claim</strong></td>
    <td>Off by default. Claims finished rewards with retries and spacing; still experimental when captchas are involved.</td>
  </tr>
  <tr>
    <td><strong>Captcha support</strong></td>
    <td>YesCaptcha, NoCaptchaAI, NopeCHA, NoptCHA, NoneCap and CapSolver.</td>
  </tr>
  <tr>
    <td><strong>Quest card buttons</strong></td>
    <td><em>Start quest first</em>, <em>Auto complete</em>, <em>Queue it</em> or <em>Unsupported</em> on every quest card.</td>
  </tr>
  <tr>
    <td><strong>Live panel</strong></td>
    <td>Progress, queue counts and quick controls above your account row.</td>
  </tr>
  <tr>
    <td><strong>Quiet by default</strong></td>
    <td>Failures retry once after 30 seconds, rate limits back off instead of spamming.</td>
  </tr>
</table>

---

<h2><img src="https://raw.githubusercontent.com/microsoft/fluentui-emoji/main/assets/Camera/3D/camera_3d.png" width="28" alt="Camera"> Screenshots</h2>

<img src=".github/assets/settings.png" alt="QuestCord-RS settings page in Discord" width="70%">

Settings live in Discord under the Questcord plugin page: notifications, queue
preference, auto enroll, activity heartbeat speed, debug logging, and the
captcha provider/API key.

<br>

<img src=".github/assets/live-panel.png" alt="QuestCord-RS live panel showing Dress to Impress being spoofed" width="70%">

The example above shows **Dress to Impress** actively being spoofed.

<table>
  <tr>
    <th>Panel element</th>
    <th>What it means</th>
  </tr>
  <tr>
    <td><strong>Dress to Impress</strong></td>
    <td>The quest currently in focus</td>
  </tr>
  <tr>
    <td><strong>Running · Spoofing video</strong></td>
    <td>Enrolled and the video runner is sending progress</td>
  </tr>
  <tr>
    <td><strong>2 queued · 15 claimable</strong></td>
    <td>Two quests waiting in the queue, fifteen finished and ready to claim</td>
  </tr>
  <tr>
    <td><strong>48% / 100%</strong></td>
    <td>Current progress on the active quest</td>
  </tr>
  <tr>
    <td><strong>Pause</strong></td>
    <td>Pause the current run</td>
  </tr>
  <tr>
    <td><strong>Cancel</strong></td>
    <td>Stop the current quest</td>
  </tr>
  <tr>
    <td><strong>Auto claim</strong></td>
    <td>Toggle automatic reward claiming</td>
  </tr>
</table>

---

<h2><img src="https://raw.githubusercontent.com/microsoft/fluentui-emoji/main/assets/Rocket/3D/rocket_3d.png" width="28" alt="Rocket"> Installation tutorial</h2>

<table>
  <tr>
    <th>Step</th>
    <th>Action</th>
    <th>Preview</th>
  </tr>
  <tr>
    <td><strong>1</strong></td>
    <td>Open Discord settings via the gear icon in the bottom-left corner.</td>
    <td><img src=".github/assets/How-To-Install/01-open-settings.png" alt="Discord gear icon" width="300"></td>
  </tr>
  <tr>
    <td><strong>2</strong></td>
    <td>Scroll the settings sidebar down to <strong>Sunbird Settings</strong>.</td>
    <td><img src=".github/assets/How-To-Install/02-scroll-to-sunbird.png" alt="Scroll down to Sunbird Settings" width="220"></td>
  </tr>
  <tr>
    <td><strong>3</strong></td>
    <td>Open the <strong>Plugins</strong> tab.</td>
    <td><img src=".github/assets/How-To-Install/03-plugins-tab.png" alt="Plugins tab" width="220"></td>
  </tr>
</table>

### Install method

<table>
  <tr>
    <th>Method</th>
    <th>Toolbar icon</th>
    <th>What to do</th>
  </tr>
  <tr>
    <td><strong>File</strong></td>
    <td>Folder</td>
    <td>Select your downloaded <code>questcord.wasm</code></td>
  </tr>
  <tr>
    <td><strong>Link</strong></td>
    <td>Chain link</td>
    <td>Paste the raw plugin link and click <strong>Install Plugin</strong></td>
  </tr>
</table>

<br>

<table>
  <tr>
    <th>Option 1 — File</th>
    <th>Option 2 — Link</th>
  </tr>
  <tr>
    <td>
      Click the <strong>folder icon</strong> in the Plugins toolbar and select your downloaded <code>questcord.wasm</code>.<br><br>
      <img src=".github/assets/How-To-Install/04-install-from-file.png" alt="Install from file" width="300">
    </td>
    <td>
      Click the <strong>link icon</strong>, paste the raw plugin link and press <strong>Install Plugin</strong>.<br><br>
      <img src=".github/assets/How-To-Install/05-install-from-url.png" alt="Install from URL" width="300">
    </td>
  </tr>
</table>

```text
https://github.com/x0cc7/QuestCord-RS/blob/main/questcord.wasm
```

After it appears in the list, check that its toggle is switched on. If it is off,
enable it — no reload is needed.

The same `questcord.wasm` file is attached to every GitHub Release alongside
`questcord.wasm.sha256`.

### After installing

Open the Questcord plugin page, pick a captcha provider, and paste your API key.

---

<h2><img src="https://raw.githubusercontent.com/microsoft/fluentui-emoji/main/assets/Gear/3D/gear_3d.png" width="28" alt="Gear"> Settings</h2>

<table>
  <tr>
    <th>Setting</th>
    <th>What it does</th>
  </tr>
  <tr>
    <td><code>showNotifications</code></td>
    <td>Show host toasts and notifications for quest events</td>
  </tr>
  <tr>
    <td><code>queuePreference</code></td>
    <td><code>videos</code>, <code>games</code> or <code>mixed</code></td>
  </tr>
  <tr>
    <td><code>autoEnrollQuests</code></td>
    <td>Add new eligible quests to the queue automatically</td>
  </tr>
  <tr>
    <td><code>activityHeartbeat</code></td>
    <td><code>fast</code>, <code>normal</code> or <code>slow</code></td>
  </tr>
  <tr>
    <td><code>debugMode</code></td>
    <td>Log extra detail to the console</td>
  </tr>
  <tr>
    <td><code>captchaProvider</code></td>
    <td>Captcha backend to use</td>
  </tr>
  <tr>
    <td><code>captchaApiKey</code></td>
    <td>Secret API key for the chosen backend</td>
  </tr>
</table>

Concurrency is fixed: up to 2 video quests and 1 game or activity quest at a
time.

---

<h2><img src="https://raw.githubusercontent.com/microsoft/fluentui-emoji/main/assets/Package/3D/package_3d.png" width="28" alt="Package"> Project structure</h2>

```mermaid
flowchart TD
    Root["QuestCord-RS"]
    Root --> Core["questcord-core<br/>logic, queue, scheduling"]
    Root --> Wasm["questcord<br/>Sunbird wasm plugin"]
    Root --> Scripts["scripts"]
    Root --> Github[".github"]
    Root --> Docs["README, CHANGELOG, LICENSE"]
    Scripts --> Build["build-plugin.ps1"]
    Github --> Workflows["workflows, templates, assets"]
```

---

<h2><img src="https://raw.githubusercontent.com/microsoft/fluentui-emoji/main/assets/Wrench/3D/wrench_3d.png" width="28" alt="Wrench"> Build</h2>

```powershell
cargo test -p questcord-core --manifest-path Cargo.toml
.\scripts\build-plugin.ps1
```

`build-plugin.ps1` needs `plugin-pack` from Sunbird and either `wasm-opt` on
`PATH` or `WASM_OPT` pointing at it. The result is written to
`dist/questcord.wasm`.

---

<h2><img src="https://raw.githubusercontent.com/microsoft/fluentui-emoji/main/assets/People%20hugging/3D/people_hugging_3d.png" width="28" alt="Community"> Community</h2>

<p align="center">
  <a href="https://discord.gg/z6EAqeK48p">
    <img src="https://img.shields.io/badge/Join%20the%20Discord-5865F2?style=for-the-badge&logo=discord&logoColor=white" alt="Join the QuestCord Discord">
  </a>
</p>

<p align="center">
  Questions, quest tips and release updates are in the <a href="https://discord.gg/z6EAqeK48p"><strong>Lynq Systems Discord</strong></a>.<br>
  You can also open the server straight from the plugin: <strong>Settings → Questcord → Join our Discord</strong>.
</p>

---

<h2><img src="https://raw.githubusercontent.com/microsoft/fluentui-emoji/main/assets/Handshake/3D/handshake_3d.png" width="28" alt="Handshake"> Contributing</h2>

Pull requests are welcome. Keep changes small and focused, run the core tests,
and describe what changed and why. See [CONTRIBUTING.md](CONTRIBUTING.md) for
the short version.

<br>

<a href="https://github.com/x0cc7/QuestCord-RS/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=x0cc7/QuestCord-RS" alt="Contributors">
</a>

---

<h2><img src="https://raw.githubusercontent.com/microsoft/fluentui-emoji/main/assets/Scroll/3D/scroll_3d.png" width="28" alt="Scroll"> License</h2>

QuestCord-RS is licensed under the **GNU Affero General Public License v3.0**.
See [LICENSE](LICENSE) for the full text.

---

<div align="center">
  <p>
    Copyright © 2026 <a href="https://github.com/x0cc7"><strong>x0cc7</strong></a>
  </p>
</div>

</div>
