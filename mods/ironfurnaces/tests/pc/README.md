# In-game tests on the Windows PC

Scripted runs behind the PARITY.md evidence. Each run starts its own offscreen game (profile `if814`, its own
control socket), does every step without a person, writes `PASS`/`FAIL` lines and screenshots, and quits.

- Sunrise Dev `814d486a73389a36d02a4e5b1e04e43edd13a439`, native build `native-814d486-00408b00a54b`, built by the
  launcher (1.3.10) from this repository at commit `91dc322` (the parity commit before PARITY.md). The test package
  has only its optional `jei` dependency line removed, because the launcher rejects it
  ([sunrise-launcher#729](https://github.com/sunrise-org/sunrise-launcher/issues/729)). The release manifest keeps it.
- Scratch worlds: creative, day with `advance_time` off, peaceful, mobs off, all sound categories muted. The sounds
  run alone plays them near-silently (master 0.01, blocks 0.5, the rest 0): at volume 0 the game skips a sound.
- `stage.ps1` builds and installs the profile; `game.ps1 -Test <script>` runs one game.

| Run | Script | Result |
|---|---|---|
| `suite-20261205-151355` | `suite.py` (all sections) | 122 pass, 0 fail |
| `config-20261205-151940` | `suite_cfg.py` with `java-config.toml` | 6 pass, 0 fail |
| `tips-20261205-152024` | `tooltips.py` (`tooltips` section) | tooltip screenshots |
| `tab-20261205-152506` | `tooltips.py` with `IF_SECTIONS=creative_tab` | 1 pass, 0 fail |
| `sounds-20261205-154023` | `sounds.py`, `game.ps1 -QuietSound` | 3 pass, 0 fail |
| `migrate-20261206-075752` | `suite_migrate.py`, `game.ps1 -OldConfig old-config.toml` (4.4.20 build) | 12 pass, 0 fail |

The creative-tab line of `suite-20261205-151355` (check 119) matched the GuideME tab, whose guide items carry an
`ironfurnaces` id, so it does not count. The check now empties the inventory and looks for
`ironfurnaces:iron_furnace`; `tab-20261205-152506` is its evidence (`shots/creative-tab.png`).

`migrate-20261206-075752` starts with only an old release's flat `config/ironfurnaces.toml` (`old-config.toml`: four values
changed, one below its range, Diamond tier left at the old default) and checks the written
`ironfurnaces-common.toml`, the kept old file, and that the furnaces use the carried values.

The outputs are in `results/` and a few screenshots in `shots/`.
