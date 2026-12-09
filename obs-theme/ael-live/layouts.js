// Written by scripts/obs_ael_live.py from LAYOUTS. Do not edit; change the script and run it again.
window.AEL_LAYOUTS = {
  "cam": {
    "number": "01",
    "title": "Full Cam",
    "corners": true,
    "slots": [],
    "width": 1920,
    "height": 1080
  },
  "pip": {
    "number": "02",
    "title": "Screen + Cam",
    "slots": [
      {
        "id": "screen",
        "x": 48,
        "y": 128,
        "w": 1216,
        "h": 684,
        "label": [
          "02",
          "Screen"
        ]
      },
      {
        "id": "cam",
        "x": 1304,
        "y": 128,
        "w": 568,
        "h": 320,
        "label": [
          "02",
          "Cam"
        ]
      }
    ],
    "panel": {
      "x": 1304,
      "y": 484,
      "w": 568,
      "h": 328
    },
    "width": 1920,
    "height": 1080
  },
  "split": {
    "number": "03",
    "title": "Streamer Split",
    "slots": [
      {
        "id": "screen",
        "x": 48,
        "y": 128,
        "w": 1216,
        "h": 684,
        "label": [
          "03",
          "Screen"
        ]
      },
      {
        "id": "cam",
        "x": 1304,
        "y": 128,
        "w": 568,
        "h": 684,
        "label": [
          "03",
          "Cam"
        ]
      }
    ],
    "width": 1920,
    "height": 1080
  },
  "screen": {
    "number": "04",
    "title": "Screen Only",
    "slots": [
      {
        "id": "screen",
        "x": 240,
        "y": 128,
        "w": 1440,
        "h": 810,
        "label": [
          "04",
          "Screen"
        ]
      }
    ],
    "width": 1920,
    "height": 1080
  },
  "vcam": {
    "number": "V1",
    "title": "Vertical Cam",
    "vertical": true,
    "corners": true,
    "slots": [],
    "width": 1080,
    "height": 1920
  },
  "vsplit": {
    "number": "V2",
    "title": "Vertical Split",
    "vertical": true,
    "slots": [
      {
        "id": "cam",
        "x": 48,
        "y": 232,
        "w": 984,
        "h": 800,
        "label": [
          "V2",
          "Cam"
        ]
      },
      {
        "id": "screen",
        "x": 48,
        "y": 1100,
        "w": 984,
        "h": 554,
        "label": [
          "V2",
          "Screen"
        ]
      }
    ],
    "width": 1080,
    "height": 1920
  }
};
