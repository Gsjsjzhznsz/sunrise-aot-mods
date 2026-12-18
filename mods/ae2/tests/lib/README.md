# In-game test kit

One kit for AE2 and every addon in this fork. It is modelled on Avaritia-Sunrise's `tests/ingame.sh`. The kit
starts its own local game through `cargo sunrise-mod run`, drives it with `sunrise-ctl`, and stops it at the end.
It never connects to a game it did not start: each run uses a fresh control socket and refuses one that already
exists.

```sh
tests/ingame.sh                    # the kit's own suite (tests/lib/selftest.sh)
tests/ingame.sh merequester        # every tests/addons/merequester/*.sh, in name order
tests/ingame.sh kit path/to/x.sh   # several suites, one game launch
```

The whole run's output goes to `docs/evidence/<name>-<commit>.log`, and screenshots are saved beside it. The
name is `ingame-<suites joined by +>`, unless `EVIDENCE_NAME` is set. The commit gets `-dirty` when `src`,
`data`, `assets`, `tests` or the manifests have changes. The exit status is 1 when any check fails.

## Adding an addon's tests

Put scripts in `tests/addons/<id>/`. Don't vendor a copy of the kit. `tests/ingame.sh` sources each script into
the same shell after the game is ready on a fresh world, so a script calls the kit's functions directly. It
doesn't launch, source the kit or exit. Keep each suite's blocks inside its own pad, away from the ones other
suites use.

```sh
section "merequester: the requester joins the network"
pad 20 -4 36 12 100
me_network 24 100 0
cmd "setblock $ME_PORT merequester:requester"
me_online "the requester is online" $ME_PORT
```

## Environment

| Variable | Default |
|---|---|
| `SDK` | `~/.local/share/sunrise-dev/814d486/sunrise-linux-x86_64` (the pinned Sunrise Dev) |
| `CTL` | `$SDK/sunrise-ctl` |
| `RESOURCES` | `$SDK/.local/sunrise-client/26.3` |
| `GAME_DIR` | `target/ingame/game` in this checkout; the game log is `target/ingame/game.log` |
| `WORLD` | `AE2Ingame`, deleted and made again each run |
| `SOCK` | `$XDG_RUNTIME_DIR/ae2-ingame-<pid>.sock` |
| `EVIDENCE` | `docs/evidence` |
| `SHOW_WINDOW=1` | shows the game window. By default the game runs offscreen, so it never takes the mouse or the focus. |

The game runs in creative mode on test terrain, at render distance 4. It is always day, the weather is clear, the
difficulty is peaceful and tile drops are on.

## `kit.sh`

- **Game control:** `c ARGS` runs `sunrise-ctl` on this run's socket. `cmd COMMAND` runs a command and discards
  the reply, and `say COMMAND` prints the reply's JSON. `w TICKS` waits. `hand ITEM [N]` puts an item in hotbar
  slot 1 and selects it. `face X Y Z [DIST]` stands the player DIST blocks south of a block, facing it.
- **Asserts:** `check NAME TEXT PATTERN`, `nocheck NAME TEXT PATTERN`, `same NAME GOT WANT`, `ok NAME`,
  `no NAME DETAIL`, `skip NAME`.
  - `eventually NAME TRIES TICKS PATTERN COMMAND...` is for state the server settles over a few ticks.
  - `section TITLE` prints a heading.
- **World:**
  - `pad X0 Z0 X1 Z1 Y` makes a stone floor with air above it and keeps the area loaded.
  - `kit_relaunch` saves the world, stops the game and starts it again on the same world.
  - `ae2_config SECTION KEY VALUE` edits `config/ae2/common.json` for the next launch (VALUE is JSON).
- **Evidence:** `shot NAME` saves the next frame as `<log stem>-NAME.png`.

## `me.sh`: the powered ME network

`me_network X Y Z [CELL]` places these blocks in a row along +x:

1. a creative energy cell (`ME_ENERGY`)
2. a controller (`ME_CONTROLLER`)
3. a drive holding CELL, a 64k item cell by default (`ME_DRIVE`)
4. an interface (`ME_IFACE`)

Two fluix cables run south from the controller. `ME_PORT` is the free spot at the end of the cables, so a block
set there joins the network. Each variable holds `X Y Z`.

| Function | What it does |
|---|---|
| `me_node X Y Z [SIDE]` | Prints AE2's view of a node from `/ae2debug node`, either `node grid=N online=B ... channels=N` or `node: no grid` |
| `me_online NAME X Y Z`, `me_offline NAME X Y Z` | Asserts the node is or isn't online, within 100 ticks |
| `me_insert ITEM N` | Inserts items into storage through the interface's buffer, which an unconfigured interface empties into storage. It fails if the buffer doesn't empty. |
| `me_count ITEM` | Prints how many of ITEM the network holds, up to one stack (see below) |
| `me_iface_items` | Prints the interface's buffer as `<item>x<count>` words |

`me_count` sets the interface's first config slot to a stack of 64 of the item. The interface then stocks up to
that many from the network. The function reads the buffer, clears the slot (which returns the items to storage)
and closes the menu. It moves the player to the interface and uses hotbar slot 9.

Standalone parts in this fork have no block data that commands can read, and the terminal's list isn't exposed
through `sunrise-ctl menu`. That's why the count goes through the interface.
