#!/usr/bin/env python3
"""Генератор вшитой карты k-space для вкладки «Системы» (crates/abyss-core/data/map.json).

Источник — Static Data Export (SDE) CCP в формате YAML. Удобная копия — npm-пакет `eve-online-sde`
(https://www.npmjs.com/package/eve-online-sde, MIT, SDE «Uprising V21.03»):

    npm pack eve-online-sde@126.6.18
    mkdir sde && tar xzf eve-online-sde-126.6.18.tgz -C sde
    python3 -I tools/gen_map.py sde/package/sde crates/abyss-core/data/map.json

Нужны только `universe/eve/**/solarsystem.yaml` (id, security, звёздные врата), `constellation.yaml`,
`region.yaml`, `bsd/invNames.yaml` (имена) и `bsd/staStations.yaml` (NPC-станции). Вормхолы
(`universe/wormhole`) и абисс (`universe/abyssal`) не читаются; Jove-регионы без врат отбрасываются;
Pochven помечается флагом (там нет обычных врат в остальной k-space).

Формат (компактный JSON, порядок систем — по id):
    {"source": str, "generated": "YYYY-MM-DD", "regions": {id: name}, "constellations": {id: name},
     "systems": [[id, name, security, region_id, constellation_id, flags, [соседи по вратам]], ...]}
flags: бит 0 — есть NPC-станция, бит 1 — Pochven.

Разбор построчный (без полного YAML-парсера): у solarsystem.yaml ключи верхнего уровня — с нулевым отступом,
`stargates:` — блок `  <gateID>:` / `    destination: <gateID>`.
"""
import datetime
import json
import os
import sys

POCHVEN = 10000070
JOVE = {10000004, 10000017, 10000019}  # UUA-F4, J7HZ-F, A821-A: закрыты, врат нет


def unquote(v):
    v = v.strip()
    if len(v) >= 2 and v[0] == v[-1] and v[0] in "'\"":
        inner = v[1:-1]
        return inner.replace("''", "'") if v[0] == "'" else json.loads(v)
    return v


def read_names(path, wanted):
    """invNames.yaml: `- itemID: N` / `  itemName: X` — только нужные id."""
    out = {}
    cur = None
    with open(path, encoding="utf-8") as f:
        for line in f:
            if line.startswith("- itemID:"):
                cur = int(line.split(":", 1)[1])
            elif line.startswith("  itemName:") and cur in wanted:
                out[cur] = unquote(line.split(":", 1)[1])
    return out


def read_stations(path):
    systems = set()
    with open(path, encoding="utf-8") as f:
        for line in f:
            s = line.strip()
            if s.startswith("solarSystemID:"):
                systems.add(int(s.split(":", 1)[1]))
    return systems


def read_top(path, keys):
    """Значения ключей верхнего уровня (`key: value`) из YAML-файла."""
    out = {}
    with open(path, encoding="utf-8") as f:
        for line in f:
            if line[:1].isalpha():
                k, _, v = line.partition(":")
                if k in keys:
                    out[k] = v.strip()
    return out


def read_system(path):
    sid = None
    sec = None
    gates = {}  # gateID -> destination gateID
    in_gates = False
    gate = None
    with open(path, encoding="utf-8") as f:
        for line in f:
            if line[:1].isalpha():
                in_gates = line.startswith("stargates:")
                if line.startswith("solarSystemID:"):
                    sid = int(line.split(":", 1)[1])
                elif line.startswith("security:"):
                    sec = float(line.split(":", 1)[1])
                continue
            if not in_gates:
                continue
            if line.startswith("  ") and not line.startswith("   "):
                gate = int(line.strip().rstrip(":"))
            elif line.startswith("    destination:") and gate is not None:
                gates[gate] = int(line.split(":", 1)[1])
    return sid, sec, gates


def main(sde, out):
    root = os.path.join(sde, "universe", "eve")
    systems = []  # (sid, sec, region, constellation, gates)
    regions, consts = {}, {}
    for reg_dir in sorted(os.listdir(root)):
        rp = os.path.join(root, reg_dir)
        if not os.path.isdir(rp):
            continue
        rid = int(read_top(os.path.join(rp, "region.yaml"), {"regionID"})["regionID"])
        if rid in JOVE:
            continue
        regions[rid] = None
        for c_dir in sorted(os.listdir(rp)):
            cp = os.path.join(rp, c_dir)
            if not os.path.isdir(cp):
                continue
            cid = int(read_top(os.path.join(cp, "constellation.yaml"), {"constellationID"})["constellationID"])
            consts[cid] = None
            for s_dir in sorted(os.listdir(cp)):
                sp = os.path.join(cp, s_dir, "solarsystem.yaml")
                if os.path.isfile(sp):
                    sid, sec, gates = read_system(sp)
                    systems.append((sid, sec, rid, cid, gates))
    gate_sys = {g: s[0] for s in systems for g in s[4]}
    wanted = set(regions) | set(consts) | {s[0] for s in systems}
    names = read_names(os.path.join(sde, "bsd", "invNames.yaml"), wanted)
    stations = read_stations(os.path.join(sde, "bsd", "staStations.yaml"))
    rows = []
    for sid, sec, rid, cid, gates in sorted(systems):
        nb = sorted({gate_sys[d] for d in gates.values() if d in gate_sys and gate_sys[d] != sid})
        flags = (1 if sid in stations else 0) | (2 if rid == POCHVEN else 0)
        rows.append([sid, names[sid], round(sec, 6), rid, cid, flags, nb])
    doc = {
        "source": "CCP EVE Static Data Export (Uprising V21.03) via npm eve-online-sde@126.6.18; tools/gen_map.py",
        "generated": datetime.date.today().isoformat(),
        "regions": {str(k): names[k] for k in sorted(regions)},
        "constellations": {str(k): names[k] for k in sorted(consts)},
        "systems": rows,
    }
    with open(out, "w", encoding="utf-8") as f:
        json.dump(doc, f, ensure_ascii=False, separators=(",", ":"))
    print(f"{len(rows)} systems, {sum(len(r[6]) for r in rows) // 2} gate links, "
          f"{sum(r[5] & 1 for r in rows)} with stations -> {out} ({os.path.getsize(out)} bytes)")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit("usage: gen_map.py <sde dir (with universe/ and bsd/)> <out.json>")
    main(sys.argv[1], sys.argv[2])
