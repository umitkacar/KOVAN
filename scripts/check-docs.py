"""Cross-check the public guides and offline comparison with the standard library."""
from pathlib import Path
import hashlib
import json
import re
from urllib.parse import urlsplit

ROOT = Path(__file__).resolve().parents[1]
DOCS = ROOT / "docs"


def require(condition, message):
    if not condition:
        raise SystemExit(message)


def text(path):
    return path.read_text(encoding="utf-8")


def headings(path):
    names = re.findall(r"^#{1,6} (.+)$", text(path), re.M)
    return {re.sub(r"[^\w\u0307 -]", "", n.lower()).replace(" ", "-") for n in names}


def check_links():
    require("[historical matrix](comparison-archive.md)" in text(DOCS / "ROADMAP.md"),
            "Roadmap must link to the archived matrix")
    require(text(ROOT / "README.md").count("**Platform status**") == 1,
            "Keep one authoritative platform status in README")
    count = 0
    for path in [ROOT / "README.md", ROOT / "README.tr.md", *DOCS.rglob("*.md"), *DOCS.glob("*.html")]:
        source = text(path)
        require(source.count("```") % 2 == 0, f"Unclosed block in {path}")
        links = re.findall(r"\]\(([^)\s]+)\)", source)
        links.extend(re.findall(r'(?:href|src|srcset)="([^"]+)"', source))
        for link in links:
            url = urlsplit(link)
            if url.scheme or url.netloc:
                continue
            target = (path.parent / url.path).resolve() if url.path else path
            require(target.is_relative_to(ROOT) and target.exists(), f"{path}: {link}")
            if url.fragment:
                ids = (headings(target) if target.suffix == ".md"
                       else re.findall(r'\bid="([^"]+)"', text(target)))
                require(url.fragment in ids, f"Broken anchor in {path}: {link}")
            count += 1
    print(f"PASS {count} local links and anchors")


def matrix(source, heading, names):
    lines = text(source).splitlines()
    start = lines.index("| " + heading + " | " + " | ".join(names) + " |")
    rows = []
    for line in lines[start + 2:]:
        if not line.startswith("|"):
            break
        cells = [v.strip(" *") for v in line.strip("|").split("|")]
        require(len(cells) == len(names) + 1, f"Invalid row in {source}: {line}")
        rows.append(cells)
    require(len(rows) == 11, f"Expected ten rows and totals in {source}")
    return rows


def check_comparison():
    source = text(DOCS / "compare.html")
    payload = re.search(r'<script id="rubric" type="application/json">(.*?)</script>', source, re.S)
    require(payload, "Missing offline comparison data")
    data = json.loads(payload.group(1))
    names, checks, columns = (data[k] for k in ("names", "checks", "evidence"))
    require(len(set(names)) == len(names) == len(columns) == 6, "Expected six products")
    require(len(checks) == 10 and all(len(c) == 3 for c in checks), "Expected 20 checks")
    require(all(len(c) == 10 for c in columns), "Incomplete product data")
    guide = DOCS / "comparison-archive.md"
    detail = matrix(guide, "Category", names)
    readme = matrix(ROOT / "README.md", "Workflow", names)
    for row, check in enumerate(checks):
        require("| " + " | ".join(check) + " |" in text(guide), f"Check mismatch: {check}")
        require(detail[row][0] == check[0], f"Order mismatch at {check[0]}")
    for n, col in enumerate(columns, 1):
        total = 0
        for row, code in enumerate(col):
            require(code in ("-", "A", "B", "AB"), f"Invalid evidence: {code}")
            points = len(code.strip("-"))
            total += points
            require(detail[row][n] == code.replace("-", "—"), f"Evidence mismatch: {n}/{row}")
            require(readme[row][n] == (str(points) if points else "—"), f"Score mismatch: {n}/{row}")
        require(detail[-1][n] == readme[-1][n] == str(total), f"Total mismatch: {names[n-1]}")
    print("PASS 120 archived checks and six totals across all three views")

    record = json.loads(text(DOCS / "comparison-data.json"))
    full = re.search(r'<script id="full" type="application/json">(.*?)</script>', source, re.S)
    require(full, "Missing 20-check current view")
    live = json.loads(full.group(1))
    products = live["names"]
    require(record["tools"] == products == ["KOVAN 0.9", *names[1:], "Ruflo"],
            "Current comparison must include Ruflo and preserve the original products")
    for key in ("matrix", "sources", "totals", "desktop_totals_19"):
        require(set(record[key]) == set(products), f"Unexpected product set in {key}")
    require(re.fullmatch(r"https://github.com/ruvnet/ruflo/tree/[a-f0-9]{40}",
                         record["sources"]["Ruflo"]), "Pin Ruflo to a source revision")
    require(record["categories"] == [c[0] for c in checks], "Different check order")
    require(len(live["evidence"]) == len(products), "Missing current evidence column")
    full_table = matrix(DOCS / "comparison.md", "Category", live["names"])
    for n, name in enumerate(live["names"]):
        col = live["evidence"][n]
        require(len(col) == 10, f"Incomplete evidence for {name}")
        for row, category in enumerate(record["categories"]):
            value = record["matrix"][name][category]
            require(value in ("—", "A", "B", "AB"), f"Bad coverage in {name}/{category}")
            require(full_table[row][0] == category, f"Wrong category at {row}")
            require(full_table[row][n+1] == value == col[row].replace("-", "—"),
                    f"Full matrix mismatch at {name}/{category}")
        total = sum(len(code.strip("-")) for code in col)
        require(total == record["totals"][name] == int(full_table[-1][n+1]),
                f"Full coverage total mismatch for {name}")
    print(f"PASS {len(products)*20} current checks across Markdown, JSON and offline explorer")

    current = re.search(r'<script id="desktop" type="application/json">(.*?)</script>', source, re.S)
    require(current, "Missing desktop evidence")
    desktop = json.loads(current.group(1))
    require(desktop["names"] == products, "Desktop product mismatch")
    require(len(desktop["evidence"]) == len(products), "Missing desktop column")
    table = matrix(DOCS / "competition.md", "Category", products)
    summary = text(ROOT / "README.md").split("| Desktop workspace |", 1)[1].split("\n\n", 1)[0]
    scores = {}
    for line in summary.splitlines()[2:]:
        product, score, _ = [s.strip(" *") for s in line.split("|")[1:-1]]
        require(product not in scores, f"Repeated score for {product}")
        scores[product] = score
    require(set(scores) == set(products), "Unexpected desktop summary products")
    for n, col in enumerate(desktop["evidence"], 1):
        full_col = live["evidence"][n-1]
        require(products == live["names"] and col == full_col[:-1] + ["A" if "A" in full_col[-1] else "-"],
                f"Desktop must drop only the mobile check for {products[n-1]}")
        require(len(col) == 10 and col[-1] in ("-", "A"), "Desktop excludes mobile")
        for row, code in enumerate(col):
            require(code in ("-", "A", "B", "AB"), f"Invalid evidence: {code}")
            require(table[row][0] == checks[row][0], f"Desktop order mismatch at {row}")
            require(table[row][n] == code.replace("-", "—"), f"Desktop mismatch: {n}/{row}")
        total = sum(len(code.strip("-")) for code in col)
        product = products[n - 1]
        require(record["desktop_totals_19"][product] == total and table[-1][n] == str(total) and scores[product] == f"{total} / 19",
                f"Desktop total mismatch for {product}")
    print(f"PASS {len(products)*19} desktop checks and {len(products)} totals across all three views")


def check_tour():
    from xml.etree import ElementTree

    readme = text(ROOT / "README.md")
    for path in re.findall(r'(?:src|srcset)="([^"]+\.svg)"|\]\(([^)]+\.svg)\)', readme):
        name = next(part for part in path if part)
        svg = ElementTree.parse(ROOT / name).getroot()
        require(svg.get("viewBox") and svg.get("role") == "img", f"Missing SVG metadata in {name}")
        if name in ("docs/kovan.svg", "docs/media/task-flow.svg"):
            content = text(ROOT / name)
            require("@keyframes" in content and "prefers-reduced-motion" in content,
                    f"Missing motion or reduced motion fallback in {name}")
    page = text(DOCS / "index.html")
    media = DOCS / "media"
    for relative in ("media/kovan-tour.mp4", "media/cover.png"):
        require(relative in page and (DOCS / relative).is_file(), f"Missing tour asset {relative}")
    for name, signature in (("cover.png", b"\x89PNG"), ("sidebar.gif", b"GIF8")):
        with (media / name).open("rb") as f:
            require(f.read(4) == signature, f"Unexpected image header for {name}")
    with (media / "kovan-tour.mp4").open("rb") as f:
        require(f.read(8)[4:] == b"ftyp", "Unexpected video header")
    require("film.addTextTrack('captions', 'English', 'en')" in page, "Missing English tour track")
    require("film.addTextTrack('captions', 'Türkçe', 'tr')" in page, "Missing Turkish tour track")
    cues = json.loads(re.search(r"const timedText=(.*?);\n", page).group(1))
    require(len(cues) == 8 and cues[0][0] == 0 and cues[-1][1] == 31, "Check tour duration")
    tracks = {lang: text(media / f"kovan-{lang}.vtt") for lang in ("en", "tr")}
    for idx, (start, end, en, tr) in enumerate(cues):
        require(start < end and (not idx or cues[idx - 1][1] == start), "Non-contiguous cues")
        timing = f"00:00:{start:02}.000 --> 00:00:{end:02}.000 line:13% align:center\n"
        for lang, expected in (("en", en), ("tr", tr)):
            caption = tracks[lang].partition(timing)[2].split("\n", 1)[0].strip()
            require(bool(caption) and caption == expected, f"Caption drift {lang}/{idx}")
    record = json.loads(text(DOCS / "comparison-data.json"))
    for name, total in record["desktop_totals_19"].items():
        require(f"<div>{name}</div><span><i></i></span><b>{total} / 19</b>" in page,
                f"Tour score mismatch for {name}")
    print(f"PASS video and image signatures, 8 English and 8 Turkish captions and {len(record['tools'])} tour scores")


def check_paste():
    """zsh, the shell of a Mac, takes a # in a typed line for a word, so `kovan demo   # a sample` starts nothing there."""
    count = 0
    for path in [ROOT / "README.md", ROOT / "README.tr.md", *DOCS.rglob("*.md")]:
        for block in re.findall(r"^ *```(?:sh|bash|console|zsh)\n(.*?)^ *```", text(path), re.S | re.M):
            for line in block.splitlines():
                require(not re.search(r"(^|\s)#", line), f"{path}: cannot be pasted on a Mac: {line}")
            count += 1
    print(f"PASS {count} shell blocks can be pasted as they stand")


def check_translations():
    """A Turkish page may end with the mark of the English text it was made from: `<!-- en: ` and twelve signs of its SHA-256. This says when
    that text has moved on. It is no fault: the English page may go first."""
    known, behind = 0, []
    for page in sorted((DOCS / "tr").glob("*.md")):
        if mark := re.search(r"<!-- en: ([0-9a-f]{12}) -->\s*$", text(page)):
            known += 1
            if hashlib.sha256((DOCS / page.name).read_bytes()).hexdigest()[:12] != mark[1]:
                behind.append(page.name)
    print(f"PASS {known} Turkish pages know their English text" + (f"; it has moved on for {', '.join(behind)}" if behind else ""))


def check_origin():
    """Herdr's rule files: NOTICE names those that KOVAN has changed and no other one, and each of them says it in its first line."""
    folder = ROOT / "src" / "detect" / "manifests"
    sums = dict(reversed(line.split()) for line in text(folder / "herdr-0.9.5.sha256").splitlines())
    ours = {path.name: hashlib.sha256(path.read_bytes()).hexdigest() for path in folder.glob("*.toml")}
    require(sums.keys() == ours.keys(), "A rule file is not in the list of Herdr's sums, or is missing")
    changed = sorted(name for name in ours if ours[name] != sums[name])
    require(sorted(set(re.findall(r"[\w-]+\.toml", text(ROOT / "NOTICE")))) == changed, f"NOTICE has to name the changed rule files: {changed}")
    require(f"manifests {len(ours) - len(changed)} are unchanged" in " ".join(text(ROOT / "NOTICE").split()), "NOTICE: the number of unchanged rule files")
    for name in changed:
        require("changed by KOVAN" in text(folder / name).splitlines()[0], f"{name} has to say in its first line that it is changed")
    print(f"PASS {len(ours)} rule files from Herdr, {len(changed)} of them changed and named")


if __name__ == "__main__":
    check_origin()
    check_links()
    check_paste()
    check_translations()
    check_comparison()
    check_tour()
