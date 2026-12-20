---
navigation:
  title: Konfigurationsdatei
---

# Konfigurationsdatei

Serverbetreiber können die Zahlen in `config/ironfurnaces-common.toml` ändern, der Datei des Java-Mods (gleiche Abschnitte und Schlüssel, eine Java-Datei kann übernommen werden); dieser Leitfaden zeigt die Standardwerte. Ein Wert außerhalb seines Bereichs fällt auf den Standard zurück.

- `[furnaces.iron_furnace]` `speed` (jeder Ofen): Ticks pro Vorgang.
- `generation`: Generator-RF/t.
- `tier`: 0, 1 oder 2, für Fabrikreihen und Speicher (beim Regenbogenofen unter `million_furnace`).
- `[furnaces.energy]` `tier_0`, `tier_1`, `tier_2`: die Speicher.
- `[modded_furnaces.allthemodium_furnace]` `mult` (und Vibranium, Unobtainium): Vorgänge zugleich, bis 64.
- `[furnaces.rainbow_furnace]` `rainbow_generation`: RF/t des Regenbogengenerators.
- `[misc.misc]` `lightupdates = true`: Öfen geben kein Licht.
