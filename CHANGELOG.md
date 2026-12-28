# Changelog

All notable changes to QuestCord-RS are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and this project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.0-beta] - 2026-12-28

### Added

- Queue engine with persistence, resume on load, and 2 video + 1 game slots
- Video, play, and activity quest runners
- Automatic reward claims with retry, claim spacing, and alternate route handling
- Captcha solving via YesCaptcha, NoCaptchaAI, NopeCHA, NoptCHA, NoneCap, and CapSolver
- Quest card buttons: Start quest first, Auto complete, Queue it, Unsupported
- Live panel with Start/Pause, Cancel, Retry failed, and Auto claim toggle
- Host notifications and last-200 quest history

### Fixed

- Claim rejections (10008) now wait for the gate, try the alternate route, and drop the quest after a second rejection
- Rate-limited enrolls back off globally instead of firing one by one
- Dead quests (404) stay skipped across restarts
- Start/Pause and Auto claim toggles no longer reset the claim gate
