#!/usr/bin/env python3
"""The knowledge graph of the documentation. Standard library only, no network, Python 3.9 or later.

docs/wiki/concepts.json is written by people. Everything else is taken from the repository or made here:

    python3 scripts/docs-graph.py            write graph.json, the maps, the end of each wiki page, and llms.txt
    python3 scripts/docs-graph.py --check    write nothing, fail when one of them is old or a name in them is wrong

A command, a setting, a module or a test that no concept names fails the check, so a new one cannot be forgotten.
"""
from pathlib import Path
import json
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
DOCS = ROOT / "docs"
WIKI = DOCS / "wiki"
TR = DOCS / "tr" / "wiki"
SOURCE = json.loads((WIKI / "concepts.json").read_text(encoding="utf-8"))
CONCEPTS = SOURCE["concepts"]
BY_ID = {c["id"]: c for c in CONCEPTS}
REPOSITORY = "https://github.com/umitkacar/kovan-z"
BEGIN, END = "<!-- made by scripts/docs-graph.py -->", "<!-- end -->"
# What a system sets for every program, what only a test of ours reads, and KOVAN_OBSERVER, which is asked for and never arrives.
FOREIGN = {"HOME", "PATH", "PWD", "GIT_EXEC_PATH", "TMUX", "TMUX_PANE", "DISPLAY", "GNOME_TERMINAL_SERVICE", "SSH_CONNECTION", "XDG_SESSION_TYPE", "KOVAN_ORDER_LENGTH", "KOVAN_OBSERVER"}
HIDDEN_COMMANDS = {"help", "check-up", "classify-title"}
WORDS = {
    "en": {"near": "Near it", "commands": "Commands", "settings": "Settings", "code": "In the code", "deeper": "Go deeper", "tests": "Proved by",
           "map": "Map of KOVAN", "all": "All concepts", "other": "Other pages", "options": "Pane options", "and": "and"},
    "tr": {"near": "İlgili sayfalar", "commands": "Komutlar", "settings": "Ayarlar", "code": "Kodda", "deeper": "Daha derine", "tests": "Kanıtlayan testler",
           "map": "KOVAN haritası", "all": "Bütün kavramlar", "other": "Öteki sayfalar", "options": "Panel seçenekleri", "and": "ve"},
}
problems = []


def need(condition, message):
    if not condition:
        problems.append(message)


def read(path):
    return path.read_text(encoding="utf-8")


def anchors(path):
    names = re.findall(r"^#{1,6} (.+)$", read(path), re.M)
    return {re.sub(r"[^\w\u0307 -]", "", n.lower()).replace(" ", "-") for n in names}


def commands():
    """Every verb that `kovan --help` prints, from the text of the program itself."""
    text = read(ROOT / "src" / "mux.rs")
    found = set()
    for line in re.findall(r"^\s*(?:\"|\\n)?\s{0,4}kovan (?! )(.+)$", text, re.M):
        line = re.sub(r"\[[^\]]*\]|-[LSt] [A-Z]+", " ", line)
        found.update(re.findall(r" \| ([a-z]+) ID", line))
        word = line.split()
        if word and re.fullmatch(r"[a-z][a-z-]+(\|[a-z-]+)*", word[0]):
            found.update(word[0].split("|"))
    return found - HIDDEN_COMMANDS


def settings():
    found = set()
    for path in [*sorted((ROOT / "src").rglob("*.rs")), ROOT / "install.sh", ROOT / "scripts" / "bootstrap.sh"]:
        text = read(path)
        found.update(re.findall(r"(?:env::var(?:_os)?|option_env!|\bvar)\(\s*\"([A-Z][A-Z_]+)\"", text))
        if path.suffix == ".sh":
            found.update(re.findall(r"\$\{(KOVAN_[A-Z_]+)", text))
    return found - FOREIGN - {"LC_ALL", "LC_MESSAGES", "LANG", "KOVAN_LIBEVENT_NOTICE"}


def options():
    found = set()
    for path in (ROOT / "src").rglob("*.rs"):
        found.update(re.findall(r"@kovan-[a-z]+(?:-[a-z]+)*", read(path)))
    return found


def every(key):
    return {name for c in CONCEPTS for name in c[key]}


def check_names():
    """What the repository has and what the concepts name must be the same, in both directions."""
    for what, there, named in (("command", commands(), every("commands")), ("setting", settings(), every("settings")),
                               ("pane option", options(), every("options"))):
        for name in sorted(there - named):
            problems.append(f"no concept names the {what} {name}")
        for name in sorted(named - there):
            problems.append(f"the program does not know the {what} {name}")
    sources = {str(p.relative_to(ROOT)) for p in (ROOT / "src").rglob("*") if p.suffix in (".rs", ".py")}
    for name in sorted(sources ^ every("sources")):
        problems.append(f"{name}: " + ("no concept names it" if name in sources else "is not there"))
    tests = {p.name for p in (ROOT / "tests").iterdir() if not p.name.startswith((".", "__"))}
    for name in sorted(tests - every("tests") - set(SOURCE["other_tests"])):
        problems.append(f"tests/{name}: no concept names it")
    for name in sorted((every("tests") | set(SOURCE["other_tests"])) - tests):
        problems.append(f"tests/{name} is not there")
    pages = {p.name for p in DOCS.glob("*.md")}
    for name in sorted(pages - every("pages") - set(SOURCE["other_pages"]) - {"settings.md"}):
        problems.append(f"docs/{name}: the map does not lead to it")
    for name in sorted((every("pages") | set(SOURCE["other_pages"])) - pages):
        problems.append(f"docs/{name} is not there")
    listed = [f"{n}.md" for names in SOURCE["menu"].values() for n in names]
    for name in sorted(pages ^ set(listed)):
        problems.append(f"docs/{name}: " + ("the menu does not have it" if name in pages else "is in the menu and not there"))
    need(len(listed) == len(set(listed)), "the menu has a page twice")
    for c in CONCEPTS:
        need(c["group"] in SOURCE["groups"], f"{c['id']}: group {c['group']}")
        for verb, other in c["near"]:
            need(verb in SOURCE["relations"], f"{c['id']}: relation {verb}")
            need(other in BY_ID and other != c["id"], f"{c['id']}: {other}")
    joined = {o for c in CONCEPTS for _, o in c["near"]} | {c["id"] for c in CONCEPTS if c["near"]}
    need(joined == set(BY_ID), f"joined to nothing: {sorted(set(BY_ID) - joined)}")


def check_page(path, lang):
    """The hand-written part of a wiki page: its commands, settings and options are real, and it is short."""
    text = read(path).split(BEGIN)[0]
    concept = BY_ID[path.stem]
    need(text.startswith(f"# {concept[lang]}\n"), f"{path}: the title is not {concept[lang]!r}")
    for verb in re.findall(r"kovan(?: +(?:-[LSt]|--socket) +\S+)* +([a-z][a-z-]+)", "\n".join(re.findall(r"`[^`]+`|^```.*?^```", text, re.M | re.S))):
        need(verb in commands() | HIDDEN_COMMANDS, f"{path}: kovan {verb} is no command")
    for name in re.findall(r"\bKOVAN_[A-Z_]+", text):
        need(name in settings(), f"{path}: {name} is no setting")
    for name in re.findall(r"@kovan-[a-z-]+", text):
        need(name in options(), f"{path}: {name} is no pane option")
    if path.stem == "agent-state":
        shown = dict(re.findall(r'^    (Working|Blocked|Idle|Done|Down|Unknown) => "([^"]+)"' if lang == "en" else
                                r'^    (Working|Blocked|Idle|Done|Down|Unknown) => "[^"]+", "([^"]+)"', read(ROOT / "src" / "i18n.rs"), re.M))
        for name, word in shown.items():
            need(f"| {word} | `{name.lower()}` |" in text, f"{path}: the screen says {word} for {name.lower()}")
        need(len(shown) == 6, "src/i18n.rs: the six words of the screen are not where they were")
    words = len(re.sub(r"```.*?```", "", text, flags=re.S).split())
    need(words <= 520, f"{path}: {words} words, a wiki page has at most 520")
    return text


def check_numbers():
    """A number that a page names stands in the program, too. Each row: page, its words in both languages, file, and what is there."""
    for page, en, tr, source, there in SOURCE["numbers"]:
        need(there in read(ROOT / source), f"{source} no longer has {there}: look at {page}.md, which says {en!r}")
        for folder, words in ((WIKI, en), (TR, tr)):
            path = folder / f"{page}.md"
            need(not path.exists() or words in read(path), f"{path.relative_to(ROOT)} no longer says {words!r}")


def there_is(path, lang):
    """The Turkish page where there is one, and else the English one with a word about it."""
    if lang == "tr" and (DOCS / "tr" / path).exists():
        return f"[{title(DOCS / 'tr' / path)}](../{path})"
    return f"[{title(DOCS / path)}]({'../' if lang == 'en' else '../../'}{path})" + ("" if lang == "en" else " (İngilizce)")


def anchor(verb):
    found = [a for a in anchors(DOCS / "cli.md") if a == verb or a.startswith(verb + "-")]
    return f"#{verb}" if verb in found else ""


def ordered(path):
    """The anchors of a page in the order in which they stand there, without the blocks of commands."""
    names = re.findall(r"^#{1,6} (.+)$", re.sub(r"^ *```.*?^ *```", "", read(path), flags=re.S | re.M), re.M)
    return [re.sub(r"[^\w\u0307 -]", "", re.sub(r"<!--.*?-->", "", n).strip().lower()).replace(" ", "-") for n in names]


def place(name, mark, lang):
    """A part of a guide, seen from the pages of the ideas. In Turkish it is the Turkish page where there is one: the same heading by its place."""
    if lang == "tr" and (DOCS / "tr" / name).exists():
        here, there = ordered(DOCS / name), ordered(DOCS / "tr" / name)
        if not mark:
            return f"../{name}"
        if mark in here and len(here) == len(there):
            return f"../{name}#{there[here.index(mark)]}"
    return ("../" if lang == "en" else "../../") + name + (f"#{mark}" if mark else "")


def link(concept, lang):
    return f"[{concept[lang]}]({concept['id']}.md)"


def tail(concept, lang):
    """The end of a wiki page, out of the graph."""
    w = WORDS[lang]
    root = "../../" if lang == "en" else "../../../"
    out = [BEGIN, ""]
    say = {v: r["en"] if lang == "en" else r["tr_line"] for v, r in SOURCE["relations"].items()}
    near = [(say[verb][0], BY_ID[o]) for verb, o in concept["near"]]
    near += [(say[verb][1], c) for c in CONCEPTS for verb, o in c["near"] if o == concept["id"]]
    near = [f"- {phrase}: {link(c, lang)}. {c['short'][lang]}" for phrase, c in near]
    out += [f"## {w['near']}", "", *near, ""]
    rows = [(w["commands"], [f"[`kovan {v}`]({place('cli.md', anchor(v)[1:], lang)})" for v in concept["commands"]]),
            (w["settings"], [f"[`{s}`]({place('settings.md', '', lang)})" for s in concept["settings"]]),
            (w["options"], [f"[`{s}`]({place('settings.md', 'pane-options', lang)})" for s in concept["options"]]),
            (w["deeper"], [there_is(p, lang) for p in concept["pages"]]),
            (w["code"], [f"[`{s}`]({root}{s})" for s in concept["sources"]]),
            (w["tests"], [f"[`{t}`]({root}tests/{t})" for t in concept["tests"]])]
    out += ["| | |", "| --- | --- |", *[f"| **{name}** | {' · '.join(cells)} |" for name, cells in rows if cells], ""]
    out += [f"[{w['map']}](README.md)", "", END, ""]
    return "\n".join(out)


def title(path):
    return re.search(r"^# (.+)$", read(path), re.M).group(1).split(" · ")[0].split(" • ")[0]


def rows(items):
    """JSON with one item in a line, so that a change can be read."""
    return "[\n  " + ",\n  ".join(json.dumps(i, ensure_ascii=False) for i in items) + "]"


def graph():
    kinds = {v.replace(" ", "-"): {"en": v, "tr": r["tr"]} for v, r in SOURCE["relations"].items()}
    kinds |= {"command": {"en": "has the command", "tr": "komutu"}, "setting": {"en": "is changed by", "tr": "ayarı"}, "option": {"en": "is kept in", "tr": "panel seçeneği"},
              "source": {"en": "is written in", "tr": "kaynak dosyası"}, "test": {"en": "is proved by", "tr": "testi"}, "page": {"en": "is explained in", "tr": "sayfası"}}
    nodes, edges = [], []
    for c in CONCEPTS:
        nodes.append({"id": c["id"], "kind": "concept", "group": c["group"], "name": {"en": c["en"], "tr": c["tr"]}, "line": c["short"], "page": c["id"]})
        edges += [{"from": c["id"], "to": o, "kind": v.replace(" ", "-")} for v, o in c["near"]]
    for kind, key in (("command", "commands"), ("setting", "settings"), ("option", "options"), ("source", "sources"), ("test", "tests"), ("page", "pages")):
        for name in sorted(every(key)):
            node = {"id": f"{kind}:{name}", "kind": kind, "name": {"en": title(DOCS / name) if kind == "page" else f"kovan {name}" if kind == "command" else name}}
            node |= {"command": {"page": "cli"}, "setting": {"page": "settings"}, "option": {"page": "settings"}, "source": {"source": name},
                     "test": {"source": f"tests/{name}"}, "page": {"page": name.removesuffix(".md")}}[kind]
            nodes.append(node)
        edges += [{"from": c["id"], "to": f"{kind}:{name}", "kind": kind} for c in CONCEPTS for name in c[key]]
    return ('{"schema": "kovan.docs-graph.v1",\n "kinds": ' + json.dumps(kinds, ensure_ascii=False) + ',\n "nodes": ' + rows(nodes)
            + ',\n "edges": ' + rows(edges) + "}\n")


def menu():
    """Every page in the order of the menu. A page without Turkish has no `tr`, and whoever shows it can say so."""
    out = []
    for group, names in SOURCE["menu"].items():
        for name in names:
            row = {"id": name, "group": group, "en": {"file": f"docs/{name}.md", "title": title(DOCS / f"{name}.md")}}
            if (DOCS / "tr" / f"{name}.md").exists():
                row["tr"] = {"file": f"docs/tr/{name}.md", "title": title(DOCS / "tr" / f"{name}.md")}
            out.append(row)
        if group == "everyday":
            out.append({"id": "wiki", "group": "ideas", "en": {"file": "docs/wiki/README.md", "title": WORDS["en"]["map"]}, "tr": {"file": "docs/tr/wiki/README.md", "title": WORDS["tr"]["map"]}})
            out += [{"id": f"wiki/{c['id']}", "group": "ideas", **{lang: {"file": f"docs/{up}wiki/{c['id']}.md", "title": c[lang], "line": c["short"][lang]}
                     for lang, up in (("en", ""), ("tr", "tr/")) if (DOCS / up / "wiki" / f"{c['id']}.md").exists()}} for c in CONCEPTS]
    return rows(out) + "\n"


def joined(concept, lang):
    """What an idea is joined with, in words and links. A drawing of all of it is a knot that nobody can read."""
    near = {}
    for verb, other in concept["near"]:
        near.setdefault(verb, []).append(link(BY_ID[other], lang))
    say = {v: v if lang == "en" else r["tr_line"][0].lower() for v, r in SOURCE["relations"].items()}
    if not near:
        names = [link(c, lang) for c in CONCEPTS for _, other in c["near"] if other == concept["id"]]
        return f"{'carries:' if lang == 'en' else 'taşıdığı:'} {', '.join(names)}"
    return "<br>".join(f"{say[verb]}{'' if lang == 'en' else ':'} {', '.join(names)}" for verb, names in near.items())


def map_page(lang):
    w = WORDS[lang]
    n = {k: len(every(k)) for k in ("commands", "settings", "options", "sources", "tests")}
    head = {
        "en": [f"# {w['map']}", "",
               f"KOVAN in {len(CONCEPTS)} ideas. Each has one short page: what it is, how you see it, what it does not do, and where it stands in the code.", "",
               "**New here?** [Install](../install.md), then [From zero](../from-zero.md). **You know the command?** [CLI reference](../cli.md). **A message you do not understand?** [Troubleshooting](../troubleshooting.md).", ""],
        "tr": [f"# {w['map']}", "",
               f"{len(CONCEPTS)} kavramda KOVAN. Her birinin kısa bir sayfası var: nedir, nasıl görülür, neyi yapmaz ve kodda nerededir.", "",
               "**Yeni misiniz?** [Kurun](../install.md), sonra [Sıfırdan kurulum](../from-zero.md). **Anlamadığınız bir ileti mi var?** [Sorun giderme](../troubleshooting.md). **Komutu biliyor musunuz?** [Komut başvurusu](../cli.md).", ""],
    }[lang]
    out = [*head]
    for group, names in SOURCE["groups"].items():
        out += [f"## {names[lang]}", "", {"en": "| Idea | In one sentence | It |", "tr": "| Kavram | Tek cümleyle | Bağları |"}[lang], "| --- | --- | --- |",
                *[f"| **{link(c, lang)}** | {c['short'][lang]} | {joined(c, lang)} |" for c in CONCEPTS if c["group"] == group], ""]
    if lang == "en":
        out += [f"## {w['other']}", "", *[f"- [{title(DOCS / p)}](../{p}): {why}" for p, why in SOURCE["other_pages"].items()], "",
                "## How this map stays true", "",
                f"It is made from [`concepts.json`](concepts.json) and from the program: {n['commands']} commands, {n['settings']} settings, {n['options']} pane options, "
                f"{n['sources']} modules and {n['tests']} tests. `make check` fails when one of them has no concept, or when a page names one that does not exist. Names and the most important numbers are checked by the script; the sentences were read against the code by the people who built it. "
                "The whole graph is [`graph.json`](../graph.json), for a program to read.", ""]
    else:
        out += ["## Bu harita nasıl doğru kalıyor?", "",
                f"[`concepts.json`](../../wiki/concepts.json) dosyasından ve programın kendisinden üretilir: {n['commands']} komut, {n['settings']} ayar, {n['options']} panel seçeneği, "
                f"{n['sources']} modül, {n['tests']} test. Birinin kavramı yoksa ya da bir sayfa var olmayan bir şeyin adını anarsa `make check` hata verir. Adları ve en önemli sayıları betik denetler; cümleleri, o parçayı yazanlar koda karşı okudu.", ""]
    return "\n".join(out)


def llms():
    base = f"{REPOSITORY}/blob/main/"
    out = ["# KOVAN", "", "> A terminal for coding agents: it shows which agent works, which one waits for you and why, across tmux windows and computers. Local, open source, for macOS and Linux.", "",
           "KOVAN reads terminals and never types into them for you. Read AGENTS.md before you install it for a person.", "", "## Start", "",
           f"- [Install it for a person]({base}AGENTS.md): the steps, which of them the person does, and what to check",
           f"- [Every command and flag]({base}docs/cli.md)", f"- [Settings and pane options]({base}docs/settings.md)", f"- [JSON for automation]({base}docs/json-api.md)", "", "## Concepts", ""]
    out += [f"- [{c['en']}]({base}docs/wiki/{c['id']}.md): {c['short']['en']}" for c in CONCEPTS]
    out += ["", "## Pages", ""] + [f"- [{title(p)}]({base}docs/{p.name})" for p in sorted(DOCS.glob("*.md")) if p.name not in ("cli.md", "settings.md", "json-api.md")]
    out += ["", "## Türkçe", "", f"- [KOVAN haritası]({base}docs/tr/wiki/README.md)", f"- [Hızlı başlangıç]({base}docs/tr/README.md)", "", "## Data", "",
            f"- [Knowledge graph]({base}docs/graph.json): concepts, commands, settings, modules, tests, and what joins them", ""]
    return "\n".join(out)


def main():
    check, partial = "--check" in sys.argv, "--partial" in sys.argv
    check_names()
    check_numbers()
    made = {DOCS / "graph.json": graph(), DOCS / "pages.json": menu(), WIKI / "README.md": map_page("en"), TR / "README.md": map_page("tr"), ROOT / "llms.txt": llms()}
    pages = 0
    for folder, lang in ((WIKI, "en"), (TR, "tr")):
        for c in CONCEPTS:
            path = folder / f"{c['id']}.md"
            if not path.exists():
                need(partial, f"{path.relative_to(ROOT)} is not written")
                continue
            pages += 1
            made[path] = check_page(path, lang).rstrip("\n") + "\n\n" + tail(c, lang)
        for path in folder.glob("*.md"):
            need(path.stem in BY_ID or path.name == "README.md", f"{path.relative_to(ROOT)}: no such concept")
    page = read(DOCS / "settings.md") if (DOCS / "settings.md").exists() else ""
    for name in sorted(settings() | options()):
        need(f"`{name}`" in page or partial, f"docs/settings.md does not have {name}")
    for path, text in made.items():
        if check:
            need(path.exists() and read(path) == text, f"{path.relative_to(ROOT)} is old: python3 scripts/docs-graph.py")
        else:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8")
    if problems:
        sys.exit("\n".join(problems))
    g = json.loads(made[DOCS / "graph.json"])
    print(f"PASS {len(CONCEPTS)} concepts, {pages} pages, {len(g['nodes'])} nodes and {len(g['edges'])} edges, nothing without a concept")


if __name__ == "__main__":
    main()
