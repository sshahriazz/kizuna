"""One identity's tokens merged from design-tokens.json's shared groups and its own block:
the flat shape the reference page and the docs checks read (every token with its value
and use). Nothing here is written to a file.
"""


def _by_name(items):
    return {t["name"]: t for t in items}


def view(data, ident):
    sh, own = data["shared"], data["identities"][ident]
    usage = {t["name"]: t for t in sh["color"]["tokens"]}
    color = [dict(usage[t["name"]], value=t["value"], oklch=t["oklch"]) for t in own["color"]["tokens"]]
    roles = _by_name(sh["type"]["roles"])
    typ = [dict(t, usage=roles[t["name"]]["usage"]) for t in own["type"]["tokens"]]
    dens = _by_name(own["density"]["tokens"])

    def geo(group):
        out = []
        for t in sh[group]["tokens"]:
            e = dict(t)
            if t.get("density"):
                e["value"] = dens[t["name"]]["comfortable"]
            out.append(e)
        return out

    radius = [dict(t, value=r["value"]) for t, r in zip(sh["radius"]["tokens"], own["radius"]["tokens"])]
    lines = [dict(t, width=w["width"]) for t, w in zip(sh["line"]["tokens"], own["line"]["tokens"])]
    corners = [dict(t, fraction=c["fraction"], max=c["max"])
               for t, c in zip(sh["corner"]["tokens"], own["corner"]["tokens"])]
    elev = [dict(t, layers=o["layers"]) for t, o in zip(sh["elevation"]["tokens"], own["elevation"]["tokens"])]
    m_sh, m_own = sh["motion"], own["motion"]
    dur_own = _by_name(m_own["durations"])
    durations = [dict(d, **{k: v for k, v in dur_own.get(d["name"], {}).items() if k != "name"})
                 for d in m_sh["durations"]]
    easings = [dict(e, **{k: v for k, v in _by_name(m_own["easings"])[e["name"]].items() if k != "name"})
               for e in m_sh["easings"]]
    springs = [dict(s, **{k: v for k, v in _by_name(m_own["springs"])[s["name"]].items() if k != "name"})
               for s in m_sh["springs"]]
    delay_own = _by_name(m_own["delays"])
    delays = [dict(d, **{k: v for k, v in delay_own.get(d["name"], {}).items() if k != "name"})
              for d in m_sh["delays"]]
    moves = [dict(d, **{k: v for k, v in _by_name(m_own["moves"])[d["name"]].items() if k != "name"})
             for d in m_sh["moves"]]
    icon_own = _by_name(m_own["icon"])
    icon = [dict(i, **{k: v for k, v in icon_own.get(i["name"], {}).items() if k != "name"}) for i in m_sh["icon"]]
    return {
        "identity": ident, "meta": own["meta"], "version": data["version"], "themes": data["themes"],
        "color": {"tokens": color, "scales": own["color"]["scales"], "contrast": own["color"]["contrast"],
                  "people": own["color"]["people"]},
        "type": {"tokens": typ, "faces": own["type"]["faces"], "scaling": sh["type"]["scaling"]},
        "space": {"tokens": geo("space")}, "size": {"tokens": geo("size"), "presence": sh["size"]["presence"]},
        "layout": {"tokens": geo("layout")}, "radius": {"tokens": radius},
        "corner": {"tokens": corners}, "line": {"tokens": lines},
        "density": {"tokens": own["density"]["tokens"], "type": sh["density"]["type"]},
        "elevation": {"tokens": elev, "levels": sh["elevation"]["levels"], "rules": own["elevation"]["rules"]},
        "motion": {"durations": durations, "delays": delays, "moves": moves, "easings": easings, "springs": springs,
                   "icon": icon, "emoji": m_sh["emoji"], "loops": m_sh["loops"], "movement": m_sh["movement"],
                   "burst": m_own["burst"], "spring_epsilon": m_sh["spring_epsilon"],
                   "reduce_motion": m_sh["reduce_motion"]},
        "icons": own["icons"],
    }
