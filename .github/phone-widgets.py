# SPDX-License-Identifier: Apache-2.0
"""Puts the widgets on the first page of a simulator that is switched off."""

import plistlib
import sys
import uuid

path, app = sys.argv[1:]
with open(path, "rb") as file:
    state = plistlib.load(file)


def widget(kind, size):
    mine = str(uuid.uuid4()).upper()
    one = {
        "elementType": "widget",
        "uniqueIdentifier": mine,
        "widgetIdentifier": kind,
        "containerBundleIdentifier": app,
        "bundleIdentifier": f"{app}.widgets",
    }
    return {"iconType": "custom", "gridSize": size, "uniqueIdentifier": str(uuid.uuid4()).upper(), "elements": [one]}


page = [widget("today", "medium"), widget("start", "medium"), widget("today", "small"), widget("start", "small")]
state["iconLists"] = [page] + state.get("iconLists", [])
with open(path, "wb") as file:
    plistlib.dump(state, file, fmt=plistlib.FMT_BINARY)
