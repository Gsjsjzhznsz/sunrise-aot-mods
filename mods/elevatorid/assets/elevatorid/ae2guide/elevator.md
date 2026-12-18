# Elevator

Elevators take you straight up or down to the next elevator in the same column.

Stand on one and **jump** to go up, or **sneak** to go down. You may be up to four blocks above it. The next elevator above or below is used, within 384 blocks by default, as long as nothing solid stands on top of it.

Using an elevator makes a sound and costs nothing, unless the server turned on `useXP` in `elevatorid-common.toml`. With `sameColor` on, an elevator only leads to one of its own colour.

Elevators come in 16 colours. Any elevator with a dye makes one of that dye's colour.

A column of elevators, each leading to the next (drag to turn it):

<GameScene zoom="3" interactive={true}>
  <ImportStructure src="scenes/column.snbt" />
</GameScene>

<RecipeFor id="elevator_white" />

<RecipeFor id="elevator_black" />

Right-click one with an empty hand for its options. It can look like another block: see [Camouflage](camouflage.md). It can also turn you as you arrive: see [Directional Elevators](directional.md).
