#!/usr/bin/env python3
"""Download fresh OpenStreetMap data for each campus in config/campuses.json.

    python3 scripts/fetch_osm.py            # all campuses

Writes data/osm/<id>.json in Overpass `out geom` format, which the Rust engine reads.
Then rebuild the viewer bundle with:  cargo run --release -p campus-bake -- config/campuses.json --web public/data
"""
import json, sys, time, urllib.parse, urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ENDPOINTS = [
    "https://overpass-api.de/api/interpreter",
    "https://maps.mail.ru/osm/tools/overpass/api/interpreter",
    "https://overpass.private.coffee/api/interpreter",
]
# Area fetched around each campus origin (metres north/south, east/west).
HALF = {"hyderabad": (950, 1100)}

def bbox(lat, lon, dn, de):
    import math
    dlat = dn / 111_320
    dlon = de / (111_320 * math.cos(math.radians(lat)))
    return f"{lat - dlat:.5f},{lon - dlon:.5f},{lat + dlat:.5f},{lon + dlon:.5f}"

def query(b):
    sel = ["way[building]", "relation[building]", "way[highway]", "way[landuse]", "relation[landuse]",
           "way[leisure]", "relation[leisure]", "way[natural]", "relation[natural]", "way[amenity]",
           "relation[amenity]", "way[water]", "way[waterway]", "node[natural=tree]", "way[natural=tree_row]",
           "node[amenity]", "way[barrier=wall]"]
    body = "".join(f"{s}({b});" for s in sel)
    # `out geom;` (not `out geom tags;`): keeps relation members and their geometry.
    return f"[out:json][timeout:120];({body});out geom;"

def fetch(q):
    data = urllib.parse.urlencode({"data": q}).encode()
    for attempt in range(4):
        for ep in ENDPOINTS:
            try:
                req = urllib.request.Request(ep, data=data, headers={"User-Agent": "isb-open-campus-map/0.1"})
                with urllib.request.urlopen(req, timeout=180) as r:
                    txt = r.read().decode()
                if txt.startswith("{"):
                    return json.loads(txt)
                print(f"  {ep}: {txt[:80]!r}", file=sys.stderr)
            except Exception as e:  # noqa: BLE001
                print(f"  {ep}: {e}", file=sys.stderr)
        time.sleep(10 * (attempt + 1))
    raise SystemExit("All Overpass endpoints failed; try again later.")

def main():
    campuses = json.loads((ROOT / "config/campuses.json").read_text())
    want = set(sys.argv[1:])
    for c in campuses:
        if want and c["id"] not in want:
            continue
        if "osm_bbox" in c:  # same area the website's "Update map" uses
            b = ",".join(f"{v:.5f}" for v in c["osm_bbox"])
        else:
            dn, de = HALF.get(c["id"], (1000, 1000))
            b = bbox(*c["origin"], dn, de)
        print(f"{c['name']}: {b}")
        doc = fetch(query(b))
        out = ROOT / c["data"]
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(json.dumps(doc, separators=(",", ":")))
        print(f"  {len(doc['elements'])} elements -> {out.relative_to(ROOT)}")

if __name__ == "__main__":
    main()
