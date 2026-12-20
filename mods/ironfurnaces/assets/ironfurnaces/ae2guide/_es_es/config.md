---
navigation:
  title: Archivo de configuración
---

# Archivo de configuración

Los administradores pueden cambiar los números en `config/ironfurnaces-common.toml`, el archivo del mod de Java (mismas secciones y claves, así que sirve un archivo de Java); esta guía muestra los valores por defecto. Un valor fuera de su rango vuelve al de por defecto.

- `[furnaces.iron_furnace]` `speed` (cada horno): ticks por fundición.
- `generation`: RF/t del generador.
- `tier`: 0, 1 o 2, para filas de fábrica y reserva (el del horno arcoíris está en `million_furnace`).
- `[furnaces.energy]` `tier_0`, `tier_1`, `tier_2`: las reservas.
- `[modded_furnaces.allthemodium_furnace]` `mult` (y vibranium, unobtainium): fundiciones a la vez, hasta 64.
- `[furnaces.rainbow_furnace]` `rainbow_generation`: RF/t del generador arcoíris.
- `[misc.misc]` `lightupdates = true`: los hornos no dan luz.
