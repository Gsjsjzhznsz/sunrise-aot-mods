"""Exercise the real upgrade slots in the open drawer menu through sunrise-ctl."""

import json
from pathlib import Path
import subprocess
import sys


def main():
    ctl, socket, out = sys.argv[1:]
    evidence = Path(out)

    def request(*args):
        command = [ctl, "--socket", socket, "--timeout", "20", *map(str, args)]
        return json.loads(subprocess.check_output(command, encoding="utf-8"))

    def menu(label):
        state = request("menu")
        (evidence / f"{label}.json").write_text(json.dumps(state, indent=2))
        return state

    def require_item(state, slot_id, item):
        stack = next((slot["stack"] for slot in state["slots"] if slot["slot"] == slot_id), None)
        if not stack or stack["item"] != f"storagedrawers:{item}" or stack["count"] != 1:
            raise AssertionError(f"slot {slot_id}: expected one {item}, got {stack}")

    require_item(menu("upgrades-before"), 100000, "upgrade_iron")
    request("click-slot", 100000)
    request("wait", 4)
    request("click-slot", 100001)
    request("wait", 4)
    require_item(menu("upgrades-after-click"), 100001, "upgrade_iron")

    request("click-slot", 2)
    request("wait", 4)
    ui = request("ui")
    (evidence / "upgrades-layout.json").write_text(json.dumps(ui, indent=2))
    slots = {widget["id"]: widget["bounds"] for widget in ui["widgets"]}
    points = []
    for slot_id in ("slot-100002", "slot-100003"):
        x, y, width, height = slots[slot_id]
        points.extend((x + width / 2, y + height / 2))
    # The first slot is entered on press, and the second by pointer movement.
    request("drag-at", "right", *points)
    request("wait", 6)
    after = menu("upgrades-after-drag")
    require_item(after, 100002, "upgrade_gold")
    require_item(after, 100003, "upgrade_gold")
    if after["carried"] is not None:
        raise AssertionError(f"drag left a carried stack: {after['carried']}")
    request("screenshot", evidence.resolve() / "upgrades_installed.png")


if __name__ == "__main__":
    main()
