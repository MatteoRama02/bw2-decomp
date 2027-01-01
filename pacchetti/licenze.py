"""Raccoglie le licenze delle librerie Rust incluse nel programma.

Uso: python licenze.py USCITA.txt PIATTAFORMA...
"""
import json, pathlib, subprocess, sys

out, targets = sys.argv[1], sys.argv[2:]
found = {}
for target in targets:
    data = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target]))
    packages = {p["id"]: p for p in data["packages"]}
    nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
    todo, seen = [i for i, p in packages.items() if p["name"] == "bw2-viewer"], set()
    while todo:
        i = todo.pop()
        if i in seen:
            continue
        seen.add(i)
        # Gli strumenti di sola compilazione non finiscono nel programma.
        todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    for i in seen:
        p = packages[i]
        if p["source"]:
            found[p["name"], p["version"]] = p

# Le licenze accettate, dalla preferita.
STANDARD = {"MIT": "mit", "Apache-2.0": "apache-2.0", "MPL-2.0": "mpl-2.0", "CC0-1.0": "cc0-1.0"}
texts, missing, standard = {}, [], set()
parts = ["bw2-decomp include queste librerie, ognuna con la propria licenza.\n"]
for (name, version), p in sorted(found.items()):
    licence = p["license"] or p["license_file"] or "?"
    parts.append(f"{name} {version}: {licence}\n  https://crates.io/crates/{name}/{version}\n")
    folder = pathlib.Path(p["manifest_path"]).parent
    files = [f for f in sorted(folder.iterdir()) if f.is_file()
             and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "COPYRIGHT", "NOTICE", "UNLICENSE"))]
    if not files:
        # Il pacchetto non porta il testo: si usa quello ufficiale, con gli autori dichiarati.
        known = next((t for k, t in STANDARD.items() if k in licence), None)
        if known is None:
            missing.append(f"{name} {version} ({licence})")
            continue
        authors = ", ".join(p["authors"]) or f"The {name} authors, {p['repository']}"
        parts.append(f"{name} {version}\n  Copyright: {authors}\n  Testo in fondo: {known}\n")
        standard.add(known)
    for f in files:
        texts.setdefault(f.read_text("utf-8", "replace").strip(), []).append(f"{name} {version}")
if missing:
    sys.exit("Licenze senza testo: " + ", ".join(missing))
for text, names in texts.items():
    parts.append("=" * 78 + "\n" + ", ".join(names) + "\n\n" + text + "\n")
for name in sorted(standard):
    text = (pathlib.Path(__file__).parent / "licenze" / f"{name}.txt").read_text("utf-8")
    parts.append("=" * 78 + f"\nTesto standard: {name}\n\n" + text)
pathlib.Path(out).write_text("\n".join(parts), "utf-8")
print(len(found), "librerie,", len(texts), "testi")
