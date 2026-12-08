# Contributing to Holo Damage Indicator (Sunrise)

Thanks for helping port and maintain Holo Damage Indicator for Sunrise. The port follows the original client-side feature set: damage and healing indicators, configurable formatting, source filtering, and animation presets.

## Before opening an issue

- Search existing issues and pull requests for the same report or proposal.
- Use the issue forms for bugs and feature requests.
- For behavior changes, compare against the [original MIT mod](https://github.com/tricube3/holo-damage-indicator) and describe whether the change preserves or intentionally departs from it.
- For bug reports, include the Sunrise build, mod version or commit, client/server context, reproduction steps, and relevant logs. Remove private information before sharing.

## Development setup

Install Rust and Sunrise's `cargo sunrise-mod` tool. Builds must use the Sunrise version pinned in `sunrise-mod.toml` and the SDK fetched by the tool into `.sunrise/`.

```sh
cargo sunrise-mod check
cargo sunrise-mod build
cargo test
```

The README describes the player-facing features. See [the development guide](docs/development.md) for manual verification and [the architecture notes](docs/architecture.md) for implementation decisions. If a change affects rendering or animation, list the specific manual checks performed in the pull request.

## Branch workflow

- `main` is the only long-lived branch and contains reviewed changes and releases.
- Create short-lived topic branches from the latest `main`, then open a pull request back to `main`.
- Use descriptive prefixes: `feature/`, `fix/`, `docs/`, `refactor/`, `test/`, or `chore/`.
- Examples: `feature/animation-presets`, `fix/indicator-position`, `docs/client-settings`, `chore/release-workflow`.
- Do not commit directly to `main`, force-push shared branches, or delete shared branches.
- Keep pull requests focused. Update the README when player-facing behavior changes and `docs/architecture.md` when technical decisions change.

## Commit messages

Use a concise Conventional Commit subject:

```text
<type>(optional-scope): <imperative summary>
```

Common types: `feat`, `fix`, `docs`, `refactor`, `test`, `chore`, `build`, and `ci`.

```text
feat(animation): add floating damage animation
fix(render): keep indicators attached to moving entities
docs: describe client settings
```

Write subjects in English, use one logical change per commit, and omit the trailing period. Avoid committing generated build output or `.sunrise/` SDK files.

## Architecture guidelines

- Port behavior, not Java implementation details: use public Sunrise APIs for damage observation, rendering, and settings.
- Keep animation, formatting, filtering, and timing logic in plain functions that can be unit tested.
- Store user preferences in Sunrise's client settings; keep live indicators and animation progress as transient runtime state.
- Treat world changes, disconnect, and mod unload as explicit reset paths.
- Avoid server hooks, networking, and mandatory dependencies unless a concrete feature requires them.
- Record API limitations and deviations from the original mod in `docs/architecture.md`.

## Pull requests

Explain the user-visible change, implementation approach, and any API assumptions. Include linked issues, build/check results, and in-game verification steps where relevant. The original mod is MIT licensed; do not introduce code or assets whose license is incompatible with MIT without discussion.

## Release process

Releases are prepared from a clean `main` checkout using Sunrise's release tooling once the project is functional and registry-ready. Verify version, changelog, icon, metadata, target game compatibility, and in-game behavior before making a release. The initial release is `0.1.0`; wait for the feature parity checks to be resolved before declaring `1.0.0`. Do not hand-edit generated release assets or signing data.

## License

By submitting Sunrise-specific contributions, you agree that they can be distributed under this repository's [PolyForm Noncommercial License 1.0.0](../LICENSE). Original Holo Damage Indicator code and assets keep their [MIT license notice](../LICENSE). Only submit code, text, and assets that you have the right to contribute.
