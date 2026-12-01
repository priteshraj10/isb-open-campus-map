#!/usr/bin/env python3
"""Expand the compact OSM transfer format back into Overpass `out geom` JSON.

Compact format: {"ts": ..., "e": [[type_char, id, tags, ...geometry]]}
  node:      ["n", id, tags, lat_e6, lon_e6]
  way:       ["w", id, tags, [dlat, dlon, dlat, dlon, ...]]   (delta-encoded, 1e-6 deg)
  relation:  ["r", id, tags, [[role, [deltas...]], ...]]
"""
import json, sys

def dec(arr):
    out, la, lo, i = [], 0, 0, 0
    while i < len(arr):
        if arr[i] is None:
            out.append(None); i += 1; continue
        la += arr[i]; lo += arr[i + 1]; i += 2
        out.append({"lat": la / 1e6, "lon": lo / 1e6})
    return out

def main(src, dst):
    c = json.load(open(src))
    els = []
    for e in c["e"]:
        t, i, tags = e[0], e[1], e[2]
        if t == "n":
            els.append({"type": "node", "id": i, "lat": e[3] / 1e6, "lon": e[4] / 1e6, "tags": tags})
        elif t == "w":
            els.append({"type": "way", "id": i, "tags": tags, "geometry": dec(e[3])})
        else:
            els.append({"type": "relation", "id": i, "tags": tags,
                        "members": [{"type": "way", "ref": 0, "role": r, "geometry": dec(g)} for r, g in e[3]]})
    json.dump({"version": 0.6, "generator": "Overpass API (expanded)",
               "osm3s": {"timestamp_osm_base": c.get("ts"),
                         "copyright": "The data included in this document is from www.openstreetmap.org. The data is made available under ODbL."},
               "elements": els}, open(dst, "w"), separators=(",", ":"))

if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
