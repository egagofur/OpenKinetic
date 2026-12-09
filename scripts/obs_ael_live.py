#!/usr/bin/env python3
"""AEL Live: builds an OBS scene collection and its overlay pages in the AEL theme (ael.egagofur.studio).

  python3 scripts/obs_ael_live.py pages      writes layouts.js and the layer pages into obs-theme/ael-live
  python3 scripts/obs_ael_live.py install    OBS must be closed. Archives every old scene collection and
                                             streamer-assets, copies the theme into OBS's folder, writes
                                             "AEL Live.json" and makes it the active collection.
  python3 scripts/obs_ael_live.py relayout   OBS must be closed. Moves the screen and camera items of the
                                             installed collection to LAYOUTS, sets each browser source's
                                             frame rate and refreshes the theme pages, keeping the devices
                                             and filters chosen in OBS.

Device sources (camera with its filters, Mac Screen, Mic/Aux), the canvases and plugin settings come from the
collection that was active before; everything visual is new. Geometry lives once, in LAYOUTS: the overlay pages
read it through layouts.js and the scene items are placed from it, so frames and sources always line up.
"""
from __future__ import annotations

import copy
import json
import shutil
import subprocess
import sys
import uuid
from datetime import datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
THEME = ROOT / "obs-theme" / "ael-live"
OBS = Path.home() / "Library" / "Application Support" / "obs-studio"
SCENES = OBS / "basic" / "scenes"
INSTALLED = OBS / "ael-live"
COLLECTION = "AEL Live"
CAPTION_URL = "http://127.0.0.1:8787/"
CSS = "body { background-color: rgba(0, 0, 0, 0); margin: 0px auto; overflow: hidden; }"

W, H = 1920, 1080
VW, VH = 1080, 1920

# x, y, w, h. Slot labels are (number, name). "panel" is the run receipt in Screen + Cam.
LAYOUTS = {
    "cam": {"number": "01", "title": "Full Cam", "corners": True, "slots": []},
    "pip": {
        "number": "02",
        "title": "Screen + Cam",
        "slots": [
            # The Mac display is 16:10, so the screen slot is too (no letterbox bars); the camera beside it in
            # portrait. y 124 leaves room for the slot labels (38 px above a slot) under the top bar (ends at 80).
            {"id": "screen", "x": 32, "y": 124, "w": 1328, "h": 830, "label": ["02", "Screen"]},
            {"id": "cam", "x": 1384, "y": 124, "w": 504, "h": 830, "label": ["02", "Cam"]},
        ],
    },
    "split": {
        "number": "03",
        "title": "Streamer Split",
        "slots": [
            # Same 16:10 screen, a little smaller, so the camera gets a wider (near 2:3) slot.
            {"id": "screen", "x": 32, "y": 124, "w": 1280, "h": 800, "label": ["03", "Screen"]},
            {"id": "cam", "x": 1336, "y": 124, "w": 552, "h": 800, "label": ["03", "Cam"]},
        ],
    },
    "screen": {
        "number": "04",
        "title": "Screen Only",
        "slots": [{"id": "screen", "x": 240, "y": 128, "w": 1440, "h": 810, "label": ["04", "Screen"]}],
    },
    "vcam": {"number": "V1", "title": "Vertical Cam", "vertical": True, "corners": True, "slots": []},
    "vsplit": {
        "number": "V2",
        "title": "Vertical Split",
        "vertical": True,
        "slots": [
            {"id": "cam", "x": 48, "y": 232, "w": 984, "h": 800, "label": ["V2", "Cam"]},
            {"id": "screen", "x": 48, "y": 1100, "w": 984, "h": 554, "label": ["V2", "Screen"]},
        ],
    },
}
for key, layout in LAYOUTS.items():
    layout["width"], layout["height"] = (VW, VH) if layout.get("vertical") else (W, H)

LAYER_PAGE = """<!doctype html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <title>AEL Live · {title} ({layer})</title>
    <link rel="stylesheet" href="tokens.css" />
    <link rel="stylesheet" href="ael.css" />
  </head>
  <body data-layout="{layout}" data-layer="{layer}">
    <script src="config.js"></script>
    <script src="layouts.js"></script>
    <script src="ael.js"></script>
  </body>
</html>
"""


def layer_pages() -> list[tuple[str, str, str]]:
    """(file, layout, layer) for every page a scene uses. Full-frame cam layouts need no ground."""
    pages = []
    for key, layout in LAYOUTS.items():
        if layout["slots"]:
            pages.append((f"{key}-under.html", key, "under"))
        pages.append((f"{key}-over.html", key, "over"))
    return pages


def write_pages() -> None:
    (THEME / "layouts.js").write_text(
        "// Written by scripts/obs_ael_live.py from LAYOUTS. Do not edit; change the script and run it again.\n"
        f"window.AEL_LAYOUTS = {json.dumps(LAYOUTS, indent=2)};\n"
    )
    for file, key, layer in layer_pages():
        (THEME / file).write_text(LAYER_PAGE.format(title=LAYOUTS[key]["title"], layer=layer, layout=key))
    print(f"pages written to {THEME}")


# ── Scene collection ──────────────────────────────────────────────────────────────────────────────


def new_uuid() -> str:
    return str(uuid.uuid4())


class Builder:
    def __init__(self, old: dict):
        self.old = old
        self.by_name = {s["name"]: s for s in old["sources"]}
        self.sources: list[dict] = []
        self.uuids: dict[str, str] = {}
        main = next(s for s in old["sources"] if s["id"] == "scene" and s.get("canvas_uuid") and not s["name"].startswith("V"))
        self.main_canvas = main["canvas_uuid"]
        self.vertical_canvas = old["canvases"][0]["info"]["uuid"] if old.get("canvases") else None
        self.scene_template = copy.deepcopy(main)
        self.item_template = copy.deepcopy(main["settings"]["items"][0])
        self.browser_template = copy.deepcopy(next(s for s in old["sources"] if s["id"] == "browser_source"))

    def keep(self, name: str, kind: str) -> str:
        """Copies a device source from the old collection unchanged, filters and all."""
        src = next((s for s in self.old["sources"] if s["name"] == name), None)
        if src is None:
            src = next((s for s in self.old["sources"] if s["id"] == kind), None)
        if src is None:
            raise SystemExit(f"no {kind} source in the old collection to reuse")
        src = copy.deepcopy(src)
        self.sources.append(src)
        self.uuids[src["name"]] = src["uuid"]
        return src["name"]

    def browser(self, name: str, *, file: str | None = None, url: str | None = None, size=(W, H), restart=False) -> str:
        fps = browser_fps(name)
        src = copy.deepcopy(self.browser_template)
        src.update(name=name, uuid=new_uuid(), filters=[], hotkeys={}, muted=False, volume=1.0)
        src["settings"] = {
            "is_local_file": file is not None,
            "width": size[0],
            "height": size[1],
            "fps": fps,
            "fps_custom": fps != 30,
            "shutdown": False,
            "restart_when_active": restart,
            "webpage_control_level": 1,
            "css": CSS,
            "reroute_audio": False,
        }
        if file is not None:
            src["settings"]["local_file"] = str(INSTALLED / file)
        else:
            src["settings"]["url"] = url
        self.sources.append(src)
        self.uuids[name] = src["uuid"]
        return name

    def item(self, name: str, rect: dict, *, vertical=False, fill=False, crop=None, item_id=1, locked=True) -> dict:
        cw, ch = (VW, VH) if vertical else (W, H)
        it = copy.deepcopy(self.item_template)
        half = ch / 2
        it.update(
            name=name,
            source_uuid=self.uuids[name],
            visible=True,
            locked=locked,
            rot=0.0,
            id=item_id,
            align=5,
            bounds_type=3 if fill else 2,
            bounds_align=0,
            bounds_crop=bool(fill),
            pos={"x": float(rect["x"]), "y": float(rect["y"])},
            pos_rel={"x": (rect["x"] - cw / 2) / half, "y": (rect["y"] - ch / 2) / half},
            scale={"x": 1.0, "y": 1.0},
            scale_rel={"x": 1.0, "y": 1.0},
            scale_ref={"x": float(cw), "y": float(ch)},
            bounds={"x": float(rect["w"]), "y": float(rect["h"])},
            bounds_rel={"x": rect["w"] / half, "y": rect["h"] / half},
            group_item_backup=False,
            private_settings={},
        )
        left, top, right, bottom = crop or (0, 0, 0, 0)
        it.update(crop_left=left, crop_top=top, crop_right=right, crop_bottom=bottom)
        return it

    def scene(self, name: str, items: list[tuple], *, vertical=False) -> str:
        src = copy.deepcopy(self.scene_template)
        src.update(name=name, uuid=new_uuid(), filters=[], hotkeys={})
        src["canvas_uuid"] = self.vertical_canvas if vertical else self.main_canvas
        built = []
        for i, (child, rect, opts) in enumerate(items, start=1):
            built.append(self.item(child, rect, vertical=vertical, item_id=i, **opts))
        src["settings"] = {"custom_size": False, "id_counter": len(built) + 1, "items": built}
        self.sources.append(src)
        self.uuids[name] = src["uuid"]
        return name


def browser_fps(name: str) -> int:
    """Render rate per browser source. Every browser renders all the time, hidden or not, on the CPU (browser
    hardware acceleration is off: it crashed OBS's CEF on macOS), so only the captions run at the full 30 fps.
    The frame and ground pages only tick a clock and pulse a dot; the holding scenes animate slowly."""
    if name.startswith("OpenKinetic Caption"):
        return 30
    if name in ("AEL · Starting Soon", "AEL · Be Right Back", "AEL · Ending"):
        return 20
    return 10


def full(vertical=False) -> dict:
    return {"x": 0, "y": 0, "w": VW if vertical else W, "h": VH if vertical else H}


def slot(layout: str, sid: str) -> dict:
    return next(s for s in LAYOUTS[layout]["slots"] if s["id"] == sid)


def build(old: dict) -> tuple[dict, list[str], list[str]]:
    b = Builder(old)
    cam_raw = b.keep("OsmoPocket3 Cam", "macos-avcapture")
    screen = b.keep("Mac Screen", "screen_capture")

    # The camera's own 16:9 crop, as the old "[SRC] Cam Clean" did it (the raw feed is portrait).
    old_cam_item = next(
        (s["settings"]["items"][0] for s in old["sources"] if s["id"] == "scene" and s["settings"]["items"] and s["settings"]["items"][0]["name"] == cam_raw and s["name"].startswith("[SRC]")),
        None,
    )
    crop = tuple(old_cam_item[k] for k in ("crop_left", "crop_top", "crop_right", "crop_bottom")) if old_cam_item else (0, 0, 0, 0)
    cam = b.scene("[SRC] Cam 16:9", [(cam_raw, full(), {"fill": True, "crop": crop})])

    caption = b.browser("OpenKinetic Caption", url=CAPTION_URL)
    vcaption = b.browser("OpenKinetic Caption (Vertical)", url=CAPTION_URL, size=(VW, VH))
    page = {key: b.browser(f"AEL · {LAYOUTS[key]['title']} frame", file=file, size=(LAYOUTS[key]["width"], LAYOUTS[key]["height"])) for file, key, layer in layer_pages() if layer == "over"}
    ground = {key: b.browser(f"AEL · {LAYOUTS[key]['title']} ground", file=file, size=(LAYOUTS[key]["width"], LAYOUTS[key]["height"])) for file, key, layer in layer_pages() if layer == "under"}
    starting = b.browser("AEL · Starting Soon", file="starting.html")
    brb = b.browser("AEL · Be Right Back", file="brb.html")
    ending = b.browser("AEL · Ending", file="ending.html")

    plain = {}
    fill = {"fill": True}
    # The vertical caption sits a little higher: phone apps cover the bottom of the frame.
    vcap_rect = {"x": 0, "y": -220, "w": VW, "h": VH}

    order = [
        b.scene("00 · Starting Soon", [(starting, full(), plain)]),
        b.scene("01 · Full Cam", [(cam, full(), fill), (page["cam"], full(), plain), (caption, full(), plain)]),
        b.scene(
            "02 · Screen + Cam",
            [(ground["pip"], full(), plain), (screen, slot("pip", "screen"), plain), (cam_raw, slot("pip", "cam"), fill), (page["pip"], full(), plain), (caption, full(), plain)],
        ),
        b.scene(
            "03 · Streamer Split",
            [(ground["split"], full(), plain), (screen, slot("split", "screen"), plain), (cam_raw, slot("split", "cam"), fill), (page["split"], full(), plain), (caption, full(), plain)],
        ),
        b.scene("04 · Screen Only", [(ground["screen"], full(), plain), (screen, slot("screen", "screen"), plain), (page["screen"], full(), plain), (caption, full(), plain)]),
        b.scene("05 · Be Right Back", [(brb, full(), plain)]),
        b.scene("06 · Ending", [(ending, full(), plain)]),
    ]
    vertical = []
    if b.vertical_canvas:
        vertical = [
            b.scene("V1 · Vertical Cam", [(cam_raw, full(True), fill), (page["vcam"], full(True), plain), (vcaption, vcap_rect, plain)], vertical=True),
            b.scene(
                "V2 · Vertical Split",
                [(ground["vsplit"], full(True), plain), (cam_raw, slot("vsplit", "cam"), fill), (screen, slot("vsplit", "screen"), plain), (page["vsplit"], full(True), plain), (vcaption, vcap_rect, plain)],
                vertical=True,
            ),
        ]

    transitions = []
    for t in old.get("transitions", []):
        if t["id"] == "move_transition":
            t = copy.deepcopy(t)
            t["settings"].pop("path", None)  # the old stinger belongs to the archived theme
            transitions.append(t)
    current_transition = transitions[0]["name"] if transitions else "Fade"

    collection = {
        "name": COLLECTION,
        "AuxAudioDevice1": old.get("AuxAudioDevice1"),
        "groups": [],
        "scene_order": [{"name": n} for n in order + [cam]],
        "current_scene": order[0],
        "current_program_scene": order[0],
        "canvases": old.get("canvases", []),
        "current_transition": current_transition,
        "transition_duration": old.get("transition_duration", 450),
        "transitions": transitions,
        "quick_transitions": old.get("quick_transitions", []),
        "saved_projectors": [],
        "preview_locked": False,
        "scaling_enabled": False,
        "scaling_level": 0,
        "scaling_off_x": 0.0,
        "scaling_off_y": 0.0,
        "virtual-camera": old.get("virtual-camera", {"type2": 3}),
        "modules": old.get("modules", {}),
        "resolution": {"x": W, "y": H},
        "version": old.get("version", 2),
        "sources": b.sources,
    }
    for k in [k for k, v in collection.items() if v is None]:
        del collection[k]
    return collection, order, vertical


def obs_running() -> bool:
    return subprocess.run(["pgrep", "-x", "OBS"], capture_output=True).returncode == 0


def set_ini(path: Path, values: dict[str, str]) -> None:
    lines = path.read_text().splitlines()
    for key, value in values.items():
        for i, line in enumerate(lines):
            if line.startswith(key + "="):
                lines[i] = f"{key}={value}"
                break
    path.write_text("\n".join(lines) + "\n")


def install() -> None:
    if obs_running():
        raise SystemExit("OBS is running. Quit OBS first: it rewrites the active collection when it quits.")
    write_pages()
    user_ini = OBS / "user.ini"
    active_file = next((l.split("=", 1)[1] for l in user_ini.read_text().splitlines() if l.startswith("SceneCollectionFile=")), None)
    source = SCENES / active_file if active_file else None
    if not source or not source.exists() or source.name == f"{COLLECTION}.json":
        # Rebuilding: take the devices from the newest archived collection.
        archived = sorted((OBS / "archive").glob("*/scenes/*.json"), key=lambda p: p.stat().st_mtime)
        archived = [p for p in archived if not p.name.startswith(COLLECTION)]
        if not archived:
            raise SystemExit("no collection to take the camera and screen from")
        source = archived[-1]
    old = json.loads(source.read_text())
    collection, order, vertical = build(old)

    stamp = datetime.now().strftime("%Y%m%d-%H%M%S")
    archive = OBS / "archive" / f"before-ael-live-{stamp}"
    (archive / "scenes").mkdir(parents=True)
    for f in SCENES.iterdir():
        if f.is_file() and not f.name.startswith(COLLECTION):
            shutil.move(str(f), archive / "scenes" / f.name)
    if (OBS / "streamer-assets").exists():
        shutil.move(str(OBS / "streamer-assets"), archive / "streamer-assets")
    shutil.copy2(user_ini, archive / "user.ini")
    vconf = OBS / "plugin_config" / "vertical-canvas" / "config.json"
    if vconf.exists():
        shutil.copy2(vconf, archive / "vertical-canvas-config.json")

    if INSTALLED.exists():
        shutil.rmtree(INSTALLED)
    shutil.copytree(THEME, INSTALLED)
    (SCENES / f"{COLLECTION}.json").write_text(json.dumps(collection, indent=4))
    set_ini(user_ini, {"SceneCollection": COLLECTION, "SceneCollectionFile": f"{COLLECTION}.json"})
    if vconf.exists() and vertical:
        conf = json.loads(vconf.read_text())
        for c in conf.get("canvas", []):
            c["current_scene"] = vertical[0]
        vconf.write_text(json.dumps(conf, indent=4))

    print(f"archived old collections and streamer-assets to {archive}")
    print(f"installed theme to {INSTALLED}")
    print(f"wrote {SCENES / (COLLECTION + '.json')}: {len(order)} scenes + {len(vertical)} vertical")


# Scene, then the source names whose rect follows a layout slot.
RELAYOUT = {
    "02 · Screen + Cam": ("pip", {"Mac Screen": "screen", "OsmoPocket3 Cam": "cam"}),
    "03 · Streamer Split": ("split", {"Mac Screen": "screen", "OsmoPocket3 Cam": "cam"}),
    "04 · Screen Only": ("screen", {"Mac Screen": "screen"}),
}


def relayout() -> None:
    """Move the screen and camera items of the installed collection to the current LAYOUTS slots and refresh
    the theme pages, keeping every other setting (devices, filters, crops) the user changed in OBS."""
    if obs_running():
        raise SystemExit("OBS is running. Quit OBS first: it rewrites the active collection when it quits.")
    write_pages()
    path = SCENES / f"{COLLECTION}.json"
    data = json.loads(path.read_text())
    half = H / 2
    moved = 0
    for src in data["sources"]:
        if src.get("id") != "scene" or src["name"] not in RELAYOUT:
            continue
        layout, names = RELAYOUT[src["name"]]
        for it in src["settings"]["items"]:
            if it["name"] not in names:
                continue
            r = slot(layout, names[it["name"]])
            it["pos"] = {"x": float(r["x"]), "y": float(r["y"])}
            it["pos_rel"] = {"x": (r["x"] - W / 2) / half, "y": (r["y"] - H / 2) / half}
            it["bounds"] = {"x": float(r["w"]), "y": float(r["h"])}
            it["bounds_rel"] = {"x": r["w"] / half, "y": r["h"] / half}
            moved += 1
    for src in data["sources"]:
        if src.get("id") == "browser_source":
            fps = browser_fps(src["name"])
            src["settings"].update(fps=fps, fps_custom=fps != 30)
    shutil.copy2(path, path.with_suffix(".json.bak"))
    path.write_text(json.dumps(data, indent=4))
    for f in THEME.iterdir():
        # config.js holds the stream details the user edits in OBS's copy; never overwrite it.
        if f.is_file() and not (f.name == "config.js" and (INSTALLED / f.name).exists()):
            shutil.copy2(f, INSTALLED / f.name)
    print(f"moved {moved} items in {path.name}; theme pages copied to {INSTALLED}")


if __name__ == "__main__":
    cmd = sys.argv[1] if len(sys.argv) > 1 else "pages"
    if cmd == "pages":
        write_pages()
    elif cmd == "install":
        install()
    elif cmd == "relayout":
        relayout()
    else:
        raise SystemExit(__doc__)
