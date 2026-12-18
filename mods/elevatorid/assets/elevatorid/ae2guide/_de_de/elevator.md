# Elevator

Aufzüge bringen dich direkt nach oben oder unten zum nächsten Aufzug in derselben Säule.

Stell dich darauf und **springe**, um nach oben zu fahren, oder **schleiche**, um nach unten zu fahren. Du darfst bis zu vier Blöcke darüber stehen. Genommen wird der nächste Aufzug darüber oder darunter, standardmäßig innerhalb von 384 Blöcken, solange nichts Festes auf ihm steht.

Eine Fahrt macht ein Geräusch und kostet nichts, außer der Server hat `useXP` in `elevatorid-common.toml` eingeschaltet. Mit `sameColor` führt ein Aufzug nur zu einem seiner eigenen Farbe.

Aufzüge gibt es in 16 Farben. Ein Aufzug mit einem Farbstoff ergibt einen in dessen Farbe.

Eine Säule von Aufzügen, jeder führt zum nächsten (ziehen zum Drehen):

<GameScene zoom="3" interactive={true}>
  <ImportStructure src="scenes/column.snbt" />
</GameScene>

<RecipeFor id="elevator_white" />

<RecipeFor id="elevator_black" />

Rechtsklick mit leerer Hand öffnet seine Optionen. Er kann wie ein anderer Block aussehen: siehe [Tarnung](camouflage.md). Er kann dich bei der Ankunft drehen: siehe [Gerichtete Aufzüge](directional.md).
