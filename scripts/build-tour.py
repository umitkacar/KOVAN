"""Build one portable HTML file with the local video and coverage explorer."""
import base64
import html
from pathlib import Path
import re


ROOT = Path(__file__).resolve().parents[1]
DOCS = ROOT / "docs"
PUBLIC = "https://github.com/umitkacar/kovan-z/blob/main/"


def guide_links(page):
    """Keep long-form references usable outside the repository."""
    def rewrite(match):
        ref = match.group(1)
        path, _, anchor = ref.partition("#")
        relative = (DOCS / path).resolve(strict=True).relative_to(ROOT)
        return f'href="{PUBLIC}{relative.as_posix()}{("#" + anchor) if anchor else ""}"'

    return re.sub(r'href="([^":]+?\.md(?:#[^"]*)?)"', rewrite, page)


def main():
    landing = guide_links((DOCS / "index.html").read_text(encoding="utf-8"))
    rubric = guide_links((DOCS / "compare.html").read_text(encoding="utf-8"))
    rubric = rubric.replace('href="index.html"', 'href="#top" target="_top"')
    rubric = rubric.replace('<head>', '<head><base target="_blank">', 1)
    for name, mime in [("cover.png", "image/png"), ("kovan-tour.mp4", "video/mp4")]:
        data = base64.b64encode((DOCS / "media" / name).read_bytes()).decode("ascii")
        landing = landing.replace(f'"media/{name}"', f'"data:{mime};base64,{data}"', 1)
    landing = landing.replace('href="media/kovan-tour.mp4" download',
                              'id="save-film" download="kovan-tour.mp4"')
    landing = landing.replace('href="compare.html"', 'href="#explorer"')
    panel = (
        '<section id="explorer" style="background:#0c1016">'
        '<iframe title="Choose your comparison checks" width="100%" height="800" '
        'style="display:block;border:0;height:86vh" '
        f'srcdoc="{html.escape(rubric, quote=True)}"></iframe></section>'
    )
    landing = landing.replace('</main>', panel + '</main>', 1)
    landing = landing.replace('</body>', """
<script>
const saveFilm = document.getElementById('save-film');
saveFilm.href = document.querySelector('#tour source').src;
document.querySelector('#tour a').href = saveFilm.href;
</script>
</body>""")
    output = ROOT / "target" / "KOVAN-Desktop-Tour.html"
    output.parent.mkdir(parents=True, exist_ok=True)
    # Exclusive creation prevents accidental overwrites on repeated exports.
    with output.open("x", encoding="utf-8") as handle:
        handle.write(landing)
    print(output)


if __name__ == "__main__":
    main()
