# Ascensor

Los ascensores te llevan directamente arriba o abajo hasta el siguiente ascensor de la misma columna.

Ponte encima y **salta** para subir, o **agáchate** para bajar. Puedes estar hasta cuatro bloques por encima. Se usa el siguiente ascensor por encima o por debajo, a 384 bloques como máximo por defecto, siempre que no haya nada sólido encima de él.

Usar un ascensor hace un sonido y no cuesta nada, salvo que el servidor active `useXP` en `elevatorid-common.toml`. Con `sameColor`, un ascensor solo lleva a uno de su mismo color.

Hay ascensores de 16 colores. Un ascensor con un tinte da uno del color de ese tinte.

Una columna de ascensores, cada uno lleva al siguiente (arrastra para girarla):

<GameScene zoom="3" interactive={true}>
  <ImportStructure src="scenes/column.snbt" />
</GameScene>

<RecipeFor id="elevator_white" />

<RecipeFor id="elevator_black" />

Haz clic derecho con la mano vacía para ver sus opciones. Puede parecer otro bloque: mira [Camuflaje](camouflage.md). También puede girarte al llegar: mira [Ascensores direccionales](directional.md).
