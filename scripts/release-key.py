"""Put the public release key into release-signers and into the guides, or check that they agree.

    python3 -IB scripts/release-key.py set ~/.ssh/kovan-release.pub
    python3 -IB scripts/release-key.py check

Only the public half is read. A file that holds anything else is refused.
"""
import base64
import hashlib
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SIGNERS = ROOT / "release-signers"
START, END = "<!-- release-key -->\n", "<!-- /release-key -->"
NONE = "Releases are not signed yet. Until then a checksum shows a damaged download, not who made it.\n"
NONE_TR = "Sürümler henüz imzalı değil. O zamana dek sağlama değeri bozuk bir indirmeyi gösterir, onu kimin yaptığını değil.\n"


def signer_line(public):
    match = re.fullmatch(r"ssh-ed25519 ([A-Za-z0-9+/]+=*)(?: [^\n]*)?\n?", public)
    if not match:
        raise SystemExit("Expected one line with a public ssh-ed25519 key")
    blob = base64.b64decode(match[1], validate=True)
    if len(blob) != 51 or not blob.startswith(b"\0\0\0\x0bssh-ed25519\0\0\0 "):
        raise SystemExit("This is not a complete ssh-ed25519 key")
    # The comment of the key can hold a name or a computer. It stays out.
    return f'kovan-release namespaces="kovan-release" ssh-ed25519 {match[1]}'


def fingerprint(line):
    digest = hashlib.sha256(base64.b64decode(line.rsplit(" ", 1)[1])).digest()
    return "SHA256:" + base64.b64encode(digest).decode().rstrip("=")


def blocks(line):
    if line is None:
        return {"README.md": NONE, "docs/install.md": NONE, "README.tr.md": NONE_TR, "docs/tr/install.md": NONE_TR}
    return {
        "README.md": f"**Release key** · `{fingerprint(line)}` · [Check a download](docs/install.md#check-the-signature)\n",
        "docs/install.md": f"""The key has the fingerprint `{fingerprint(line)}`. In the folder with the downloaded files:

```sh
printf '%s\\n' '{line}' > kovan-signers
ssh-keygen -Y verify -f kovan-signers -I kovan-release -n kovan-release -s SHA256SUMS.sig < SHA256SUMS &&
  shasum -a 256 --ignore-missing -c SHA256SUMS
```

Expected: `Good "kovan-release" signature`, and `OK` behind each file that you downloaded. Anything else: do not install. A file without a line of its own is not part of the release. Look at the version in the file names, too: an older release has a good signature as well.
""",
        "README.tr.md": f"**Sürüm anahtarı** · `{fingerprint(line)}` · [İndirilen dosyayı denetleme](docs/tr/install.md#i̇mzayı-denetleyin)\n",
        "docs/tr/install.md": f"""Anahtarın parmak izi `{fingerprint(line)}`. İndirdiğiniz dosyaların bulunduğu klasörde:

```sh
printf '%s\\n' '{line}' > kovan-signers
ssh-keygen -Y verify -f kovan-signers -I kovan-release -n kovan-release -s SHA256SUMS.sig < SHA256SUMS &&
  shasum -a 256 --ignore-missing -c SHA256SUMS
```

Beklenen: `Good "kovan-release" signature` ve indirdiğiniz her dosyanın arkasında `OK`. Başka bir şey görürseniz kurmayın. Listede kendi satırı olmayan dosya sürümün parçası değildir. Dosya adlarındaki sürüme de bakın: eski bir sürümün imzası da geçerlidir.
""",
    }


def main():
    if len(sys.argv) == 3 and sys.argv[1] == "set":
        line = signer_line(Path(sys.argv[2]).read_text(encoding="ascii"))
    elif sys.argv[1:] == ["check"]:
        line = SIGNERS.read_text(encoding="ascii").removesuffix("\n") if SIGNERS.exists() else None
        if line is not None and signer_line(line.partition('" ')[2]) != line:
            raise SystemExit("release-signers must hold one line, as `set` writes it")
    else:
        raise SystemExit(__doc__)
    for name, block in blocks(line).items():
        path = ROOT / name
        text = path.read_text(encoding="utf-8")
        if text.count(START) != 1 or text.count(END) != 1:
            raise SystemExit(f"{name}: expected one place for the release key")
        before, rest = text.split(START)
        old, after = rest.split(END)
        if sys.argv[1] == "check":
            if old != block:
                raise SystemExit(f"{name}: the release key is not the one of release-signers")
        else:
            path.write_text(before + START + block + END + after, encoding="utf-8")
    if sys.argv[1] == "set":
        SIGNERS.write_text(line + "\n", encoding="ascii")
    print("PASS release key " + (fingerprint(line) if line else "not chosen yet, and the guides say so"))


if __name__ == "__main__":
    main()
