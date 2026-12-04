"""Reference renders from the installed browsers.

Chrome is the oracle: one headless run dumps the DOM / style / geometry JSON
(tools/probe.js), a second one takes the full-page screenshot. Firefox only
contributes a screenshot, as a second opinion on how much two correct
engines differ.

Both run with the network cut off, on top of the fixtures already being
hermetic (tools/extract.py).
"""

import base64
import json
import re
import subprocess
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from paths import FONT, REPO, modes_of, variant

CHROME = [
    r"C:\Program Files\Google\Chrome\Application\chrome.exe",
    r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
    "/usr/bin/google-chrome", "/usr/bin/chromium",
]
FIREFOX = [r"C:\Program Files\Mozilla Firefox\firefox.exe", "/usr/bin/firefox"]
MAX_HEIGHT = 16000
MIN_WINDOW = 520
_OUT = re.compile(r'<script type="application/json" id="lw-out"[^>]*>(.*?)</script>', re.S)

# Firefox has no flag that cuts the network; a dead proxy does.
_FIREFOX_PREFS = """
user_pref("network.proxy.type", 1);
user_pref("network.proxy.http", "127.0.0.1"); user_pref("network.proxy.http_port", 9);
user_pref("network.proxy.ssl", "127.0.0.1"); user_pref("network.proxy.ssl_port", 9);
user_pref("network.proxy.socks", "127.0.0.1"); user_pref("network.proxy.socks_port", 9);
user_pref("network.proxy.no_proxies_on", "");
user_pref("network.dns.disablePrefetch", true); user_pref("network.prefetch-next", false);
user_pref("app.update.enabled", false); user_pref("datareporting.policy.dataSubmissionEnabled", false);
user_pref("browser.shell.checkDefaultBrowser", false); user_pref("layout.css.devPixelsPerPx", "1.0");
"""


def find(candidates, what):
    for path in candidates:
        if Path(path).exists():
            return path
    raise SystemExit(f"{what} is not installed in a known location")


def fixed_font_css():
    """Every glyph of every element comes from LwFixed (1em per code point;
    tools/makefont.py). One face per style, so nothing is synthesised.

    The rule sits in a cascade layer because an important declaration in a
    layer beats every unlayered one, whatever its specificity: mail often
    says `.headline{font-family:x!important}`, which a bare `*` would lose
    to. Only a `style` attribute's `!important` still wins. lwv measures
    every family as LwFixed, so it needs no such help."""
    data = base64.b64encode(FONT.read_bytes()).decode()
    face = "@font-face{font-family:LwFixed;font-weight:1 1000;font-style:%s;src:url(data:font/ttf;base64,%s)}"
    return face % ("normal", data) + face % ("italic", data) + (
        "@layer lw{*,*::before,*::after{font-family:LwFixed!important}}"
    )


def page_for_browser(html, mode, probe):
    """The fixture plus what the harness injects, appended so the mail's own
    markup is parsed exactly as lazywebview will parse it."""
    extra = ""
    if mode == "fixed":
        extra += f"<style data-lw>{fixed_font_css()}</style>"
    if probe:
        script = (REPO / "tools" / "probe.js").read_text(encoding="utf-8")
        extra += f"<script data-lw>{script}</script>"
    return html + extra


def crop(png, width):
    """Cuts a screenshot down to the iframe when the window had to be wider."""
    from PIL import Image

    with Image.open(png) as image:
        if image.width > width:
            image.crop((0, 0, width, image.height)).save(png)


def chrome(args, profile, timeout=90):
    command = [
        find(CHROME, "Chrome"), "--headless=new", f"--user-data-dir={profile}",
        "--no-first-run", "--no-default-browser-check", "--disable-extensions",
        "--disable-background-networking", "--disable-component-update", "--disable-sync",
        "--host-resolver-rules=MAP * ~NOTFOUND", "--force-device-scale-factor=1",
        "--hide-scrollbars", "--force-color-profile=srgb", "--virtual-time-budget=4000",
        *args,
    ]
    done = subprocess.run(command, capture_output=True, timeout=timeout)
    return done.stdout.decode("utf-8", "replace")


# The fixture is shown in an iframe: its width is then exact at any size
# (headless Chrome refuses windows narrower than about 500 px, and mail's
# commonest breakpoint is 480), and `@media` sees the iframe's width.
_WRAPPER = """<!doctype html><html><body style="margin:0;overflow:hidden;background:#fff">
<iframe src="%s" style="display:block;border:0;width:%dpx;height:%dpx"></iframe>
<script>addEventListener("message", (event) => {
  const out = document.createElement("script");
  out.type = "application/json"; out.id = "lw-out"; out.textContent = event.data;
  document.documentElement.appendChild(out);
});</script></body></html>"""
VIEWPORT_HEIGHT = 800


def capture(name, path, ref_dir, width, mode, firefox=False):
    """Writes `<name>.<width>.<mode>.json` and `.png` (and `.firefox.png`)."""
    html = path.read_text(encoding="utf-8-sig")
    stem = str(ref_dir / variant(name, width, mode))
    with tempfile.TemporaryDirectory(prefix="lw-") as tmp:
        tmp = Path(tmp)
        (tmp / "probed.html").write_text(page_for_browser(html, mode, True), encoding="utf-8-sig", newline="")
        (tmp / "plain.html").write_text(page_for_browser(html, mode, False), encoding="utf-8-sig", newline="")
        frame, shot_page = tmp / "frame.html", tmp / "shot.html"
        frame.write_text(_WRAPPER % ("probed.html", width, VIEWPORT_HEIGHT), encoding="utf-8")

        dom = chrome(["--dump-dom", "--window-size=1400,1000", frame.as_uri()], tmp / "c1")
        found = _OUT.search(dom)
        if not found:
            raise RuntimeError(f"{name}: the probe left no output (did the page load?)")
        dump = json.loads(found.group(1))
        if dump["viewport"][0] != width:
            raise RuntimeError(f"{name}: the viewport is {dump['viewport'][0]} wide, not {width}")
        Path(stem + ".json").write_text(
            json.dumps(dump, ensure_ascii=False, separators=(",", ":")), encoding="utf-8"
        )

        height = max(VIEWPORT_HEIGHT, min(MAX_HEIGHT, round(dump["size"][1])))
        shot_page.write_text(_WRAPPER % ("plain.html", width, height), encoding="utf-8")
        window = f"--window-size={max(width, MIN_WINDOW)},{height}"
        png = Path(stem + ".png")
        png.unlink(missing_ok=True)
        chrome([f"--screenshot={png}", window, shot_page.as_uri()], tmp / "c2")
        if not png.exists():
            raise RuntimeError(f"{name}: Chrome wrote no screenshot")
        crop(png, width)

        if firefox:
            profile = tmp / "ff"
            profile.mkdir()
            (profile / "user.js").write_text(_FIREFOX_PREFS)
            shot = Path(stem + ".firefox.png")
            shot.unlink(missing_ok=True)
            subprocess.run(
                [find(FIREFOX, "Firefox"), "--headless", "--no-remote", "--profile", str(profile),
                 window, "--screenshot", str(shot), shot_page.as_uri()],
                capture_output=True, timeout=120,
            )
            if shot.exists():
                crop(shot, width)
    return dump


def capture_all(fixtures, widths, modes, firefox=False):
    if "fixed" in modes and not FONT.exists():
        raise SystemExit(
            f"{FONT} is missing (it is generated, not committed): "
            "python -I tools/makefont.py path/to/Ahem.ttf  (Ahem is in web-platform-tests, fonts/Ahem.ttf)"
        )
    jobs = [(n, p, d, w, m) for n, p, d in fixtures for w in widths for m in modes_of(p, modes)]
    for _, _, ref_dir in fixtures:
        ref_dir.mkdir(parents=True, exist_ok=True)
    failed = []

    def one(job):
        name, path, ref_dir, width, mode = job
        try:
            dump = capture(name, path, ref_dir, width, mode, firefox)
            return f"{variant(name, width, mode):24} {dump['size'][0]}x{dump['size'][1]}" + (
                "  quirks" if dump["quirks"] else "")
        except (RuntimeError, subprocess.TimeoutExpired, json.JSONDecodeError) as error:
            failed.append(variant(name, width, mode))
            return f"{variant(name, width, mode):24} FAILED: {error}"

    with ThreadPoolExecutor(max_workers=4) as pool:
        for line in pool.map(one, jobs):
            print(line)
    if failed:
        raise SystemExit(f"{len(failed)} reference(s) failed: {' '.join(failed)}")

