# Contributing to QuestCord-RS

Thanks for taking the time to help. This guide covers how the project is
structured, how to get a dev setup working, and what a good pull request looks
like here.

## Development setup

You need:

- Rust nightly (the pinned toolchain in `rust-toolchain.toml` is picked up automatically)
- Sunbird's `plugin-pack` binary if you want to build the wasm plugin
- `wasm-opt` from Binaryen on `PATH`, or `WASM_OPT` pointing to it

Run the core tests:

```powershell
cargo test -p questcord-core --manifest-path Cargo.toml
```

Build the plugin:

```powershell
$env:WASM_OPT = "path\to\wasm-opt.cmd"
$env:SUNBIRD_PLUGIN_PACK = "path\to\plugin-pack.exe"
.\scripts\build-plugin.ps1
```

The output is written to `dist/questcord.wasm`.

## Project layout

```text
questcord-core/   pure logic, runs on the host, unit tested
questcord/        Sunbird wasm plugin: UI, HTTP, captcha, storage
scripts/            build helper
.github/            workflows, templates, assets
```

`questcord-core` has no host imports, so keep new logic there when it can be
tested without Discord or Sunbird. The `questcord` crate is the thin wasm
shell around it.

## Branching and commits

Work on a branch, not directly on `master`:

```text
fix/claim-retry-gate
feat/quest-card-button
chore/repo-setup
```

Write commit messages as `type(scope): subject`. Keep the subject short,
lowercase, and in the imperative mood.

```text
fix(claim): wait for claim gate after 10008
feat(ui): show claimable count when auto claim is off
chore(deps): bump dependencies
docs(readme): add setup section
```

Common types: `feat`, `fix`, `docs`, `style`, `refactor`, `perf`, `test`,
`build`, `ci`, `chore`, `revert`.

## Pull requests

- One fix or feature per PR. Smaller PRs get reviewed faster.
- Fill in the pull request template.
- Add or update tests for logic changes in `questcord-core`.
- Make sure the core tests pass and mention what you tested manually.
- Link the issue the PR closes, if there is one.

Before pushing, run:

```powershell
cargo test -p questcord-core --manifest-path Cargo.toml
cargo clippy --manifest-path Cargo.toml -p questcord-core --all-targets -- -D warnings
```

## Code style

- Match the file you are editing. Indentation, naming, and helper style should
  look like the code around it.
- Keep functions small and give things clear names.
- Do not reformat untouched code.
- Avoid new dependencies unless they are needed. The core crate has none and
  should stay that way if possible.

## Releases

Versions use Semantic Versioning and stay in sync across `Cargo.toml`
and the plugin manifest. Releases are tagged as `vX.Y.Z` (prereleases like
`v0.1.0-beta` use the matching prerelease suffix). Pushing a tag runs the
Release workflow, which builds `questcord.wasm`, writes a `.sha256` checksum,
and publishes the GitHub Release.

Do not bump versions or create tags in regular pull requests. That happens as
part of a release.

## Reporting issues

Use the issue templates. For bug reports include your QuestCord-RS version,
Discord build, and the relevant DevTools log lines. For security issues follow
[SECURITY.md](SECURITY.md).

## License

By contributing, you agree that your changes are licensed under the
GNU Affero General Public License v3.0 (see [LICENSE](LICENSE)).
