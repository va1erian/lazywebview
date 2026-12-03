"""`.eml` -> hermetic HTML fixtures.

A fixture is the one canonical input both the reference browser and
lazywebview load. It must never touch the network: every image in the corpus
is remote and marketing URLs carry per-recipient tracking tokens. So remote
resources are replaced by a 1x1 grey placeholder (a `data:` URL), and
whatever could fetch or run something is dropped. Link targets (`href`) are
kept; nothing follows them.
"""

import base64
import email
import json
import re
import struct
from email import policy

from paths import EML, MAIL

# A 1x1 opaque grey GIF: the natural size of every blocked image, in both
# engines.
_GIF = (
    b"GIF89a" + struct.pack("<HHBBB", 1, 1, 0x80, 0, 0) + bytes([0xCC] * 3 + [0] * 3)
    + b"," + struct.pack("<HHHHB", 0, 0, 1, 1, 0) + bytes([2, 2, 0x44, 1, 0]) + b";"
)
PLACEHOLDER = "data:image/gif;base64," + base64.b64encode(_GIF).decode()

_REMOTE = r"(?:https?:|ftp:|//|cid:)"
_DROP_BLOCKS = re.compile(r"<(script|iframe|object|embed|noscript)\b.*?</\1\s*>", re.I | re.S)
_DROP_TAGS = re.compile(r"<(?:script|iframe|object|embed|link|base)\b[^>]*>", re.I)
_REFRESH = re.compile(r"<meta\b[^>]*http-equiv\s*=\s*[\"']?refresh[^>]*>", re.I)
_IMPORT = re.compile(r"@import\b[^;]*;", re.I)
_URL_ATTR = re.compile(
    r"(\s(?:src|background|poster|lowsrc|dynsrc|data|xlink:href)\s*=\s*)"
    r"(\"\s*" + _REMOTE + r"[^\"]*\"|'\s*" + _REMOTE + r"[^']*'|" + _REMOTE + r"[^\s>]*)",
    re.I,
)
_SRCSET = re.compile(r"\s(?:srcset|imagesrcset)\s*=\s*(\"[^\"]*\"|'[^']*'|[^\s>]*)", re.I)
_CSS_URL = re.compile(r"url\(\s*(?:\"|'|&quot;|&#39;)?\s*" + _REMOTE + r"[^)]*\)", re.I)
_LEFTOVER = re.compile(
    r"(?:\s(?:src|background|poster|srcset)\s*=\s*[\"']?\s*|url\(\s*[\"']?\s*)" + _REMOTE, re.I
)


def hermetic(html):
    html = _DROP_BLOCKS.sub("", html)
    html = _DROP_TAGS.sub("", html)
    html = _REFRESH.sub("", html)
    html = _IMPORT.sub("", html)
    html = _SRCSET.sub("", html)
    html = _URL_ATTR.sub(lambda m: f'{m.group(1)}"{PLACEHOLDER}"', html)
    html = _CSS_URL.sub(f"url({PLACEHOLDER})", html)
    leak = _LEFTOVER.search(html)
    if leak:
        raise ValueError(f"a remote reference survived: {html[leak.start():leak.start() + 80]!r}")
    return html


def html_part(path):
    with open(path, "rb") as f:
        message = email.message_from_binary_file(f, policy=policy.default)
    for part in message.walk():
        if part.get_content_type() == "text/html":
            return part.get_content()
    return None


def table_depth(html):
    depth = deepest = 0
    for tag in re.finditer(r"<(/?)table\b", html, re.I):
        depth += -1 if tag.group(1) else 1
        deepest = max(deepest, depth)
    return deepest


def extract():
    """Writes `private/mail/mNN.html` for every `private/eml/*.eml`, plus a
    manifest. Names are neutral so nothing about a mail leaks into the
    committed scoreboard."""
    MAIL.mkdir(parents=True, exist_ok=True)
    manifest = {}
    for index, path in enumerate(sorted(EML.glob("*.eml")), 1):
        html = html_part(path)
        if html is None:
            print(f"skipped (no text/html part): {path.name}")
            continue
        name = f"m{index:02}"
        html = hermetic(html)
        # The BOM outranks any <meta charset> the mail still declares.
        (MAIL / f"{name}.html").write_text(html, encoding="utf-8-sig", newline="")
        manifest[name] = {
            "source": path.name,
            "bytes": len(html.encode()),
            "table_depth": table_depth(html),
            "images": len(re.findall(r"<img\b", html, re.I)),
            "doctype": bool(re.match(r"\s*(?:<!--.*?-->\s*)*<!doctype", html, re.I | re.S)),
        }
    (MAIL / "manifest.json").write_text(
        json.dumps(manifest, indent=1, ensure_ascii=False), encoding="utf-8"
    )
    for name, info in manifest.items():
        print(f"{name}  {info['bytes'] // 1024:4} KB  tables {info['table_depth']:2} deep  "
              f"{info['images']:3} images  {'doctype' if info['doctype'] else 'quirks '}")
    return manifest
