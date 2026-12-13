import re
import sys
from pathlib import Path

sys.path.insert(
    0,
    str(
        next(p for p in Path(__file__).resolve().parents if (p / ".specify").is_dir())
        / ".specify/extensions/screen-flow/scripts/python"
    ),
)
from colorsys import hls_to_rgb
from html import escape, unescape
from math import atan2, cos, degrees, hypot, radians, sin
from urllib.parse import quote

import screen_flow
from screen_flow import Mock

assert "const MIN = 0.05," in screen_flow.INDEX_JS
screen_flow.INDEX_JS = screen_flow.INDEX_JS.replace("const MIN = 0.05,", "const MIN = 0.01,")
sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from mock_components import (
    CSS, SETTINGS_CSS, appearance, bottom_dock, box, header_button, navigation,
    row as sidebar_row, settings_action, settings_appearance, settings_general, settings_header, settings_rail,
    settings_space, settings_window, split_row, tile, window_lights,
)
from mock_tokens import FONT, RING, SETTINGS_TOKENS, UI, dimension, values

source = (UI / "OnboardingWindow.swift").read_text()
metrics = {k: int(v) for k, v in re.findall(r"static let (\w+): CGFloat = (\d+)", source)}
for entry in values:
    if entry["swift"].startswith("OnboardingMetrics.") and "expected" in entry:
        name = entry["swift"].split(".")[1]
        if name == "buttonPadding":
            assert entry["source"] == "F-Onboarding.dc.html:39" and entry["selector"] == ".ob-btn"
            assert (entry["css"], entry["expected"], metrics[name]) == ("0 14px", 14, 16)
        else:
            assert metrics[name] == entry["expected"]
assert "NSSize(width: 640, height: 480)" in source
assert metrics.items() >= dict(
    margin=48, top=44, footerHeight=32, bottom=24, gap=8, titleSize=22, bodySize=13,
    titleHeight=28, rowHeight=40, cardRadius=12, buttonHeight=32, buttonRadius=8,
    buttonPadding=16, dot=8, columnGap=16,
).items()
look = (UI / "LookPopover.swift").read_text()
width = dimension("LookPopover", "width")
assert width == 380 and width - 2 * dimension("LookPopover", "contentPadding") == 340
model = (UI / "LookEditorModel.swift").read_text()
canvas = re.search(r"fieldCanvasSize = CGSize\(width: (\d+), height: (\d+)\)", model)
field_width, field_height = map(int, canvas.groups())
assert "fieldDotDiscRadius = min(fieldCanvasSize.width, fieldCanvasSize.height) / 2" in model
disc = min(field_width, field_height) // 2
handle = disc - int(re.search(r"fieldMaxRadius = fieldDotDiscRadius - (\d+)", model)[1])
assert (field_width, field_height, disc, handle) == (340, 300, 150, 134)
for layout in ("minHeight: 564", "width: 208", "width: 26, height: 26", "width: big ? 32 : 24"):
    assert layout in look
css = """
.scene,.scene *{box-sizing:border-box}
.scene{height:100%;position:relative;font-size:13px;line-height:1.32;background:#d7e1e4;color:#1d1d1f;display:flex;align-items:center;justify-content:center;isolation:isolate}
.scene a{color:inherit;text-decoration:none;cursor:pointer}
.scene a:hover{filter:brightness(.94);outline:2px solid #438de4;outline-offset:-2px}
.scene a:focus-visible{outline:3px solid #3879cb}
.scene .veil{position:absolute;inset:0}
.scene:has(> a:last-child[aria-label="(by itself)"]) a:not([data-kind="veil"]){position:relative;z-index:3}
.scene .box{background:white;border-radius:14px;box-shadow:0 14px 42px #13233340,0 0 0 1px #0002;position:relative;overflow:hidden}
.scene .line{display:flex;align-items:center;gap:8px}
.scene .grow{flex:1}
.scene .muted{color:#6e6e73}
.scene .wizard .card{background:#f7f7f7;border-radius:12px;overflow:hidden}
.scene .item{display:flex;align-items:center;gap:8px;min-height:40px;padding:4px 12px}
.scene .item+.item{border-top:1px solid #00000014}
.scene :is(.system,.wizard,.overwrite) .btn{padding:0 16px;height:32px;display:inline-flex;align-items:center;justify-content:center;background:#00000012;border-radius:8px;font-weight:500;white-space:nowrap}
.scene .primary{background:#1d1d1f;color:white}
.scene .wizard{width:640px;height:480px;padding:44px 48px 24px;display:flex;flex-direction:column}
.scene .wizard .heading{font-size:22px;font-weight:650;line-height:28px;margin-bottom:8px}
.scene .footer{position:absolute;left:48px;bottom:24px;width:544px;display:flex;align-items:center;gap:8px}
.scene .side{width:240px;height:100%;display:flex;flex-direction:column;position:relative}
.scene .paper{flex:1;height:calc(100% - 20px);margin-right:10px;background:#fffefa;border-radius:12px;padding:50px 60px;color:#223836}
.scene .menu{position:absolute;display:flex;flex-direction:column;background:#fafafa;color:#242425;padding:5px;width:188px;border-radius:10px;box-shadow:0 8px 24px #0003,0 0 0 1px #0002}
.scene .menu>*{display:flex;align-items:center;min-height:32px;padding:5px 10px;border-radius:5px}
.scene .menu a:hover{background:#2674de;color:white}
.scene .editor{position:absolute;width:380px;min-height:564px;display:flex;flex-direction:column;gap:10px;padding:16px 20px;border-radius:16px;box-shadow:0 16px 45px #0003,0 0 0 1px #0002}
.scene .editor .line{gap:6px}
.scene .tool{width:32px;height:32px;border-radius:8px;display:grid;place-items:center;font-size:19px}
.scene .chip{width:26px;height:26px;border-radius:50%;box-shadow:inset 0 0 0 1px #0002}
.scene .point{position:absolute;border-radius:50%;border:2px solid white;box-shadow:0 2px 6px #0004;transform:translate(-50%,-50%)}
.scene.sample .editor,.scene.sample .system,.scene.sample .menu{position:relative;left:auto!important;top:auto!important}
.scene.sample .editor:before{display:none}
.scene.sample{height:auto;background:none}
.scene a.hot:not([data-kind="veil"],[data-kind="point"]){position:relative}
.scene a.hot:not([data-kind="veil"])::after{content:"";position:absolute;left:50%;top:50%;transform:translate(-50%,-50%);min-width:44px;min-height:44px;width:100%;height:100%}
.scene .system{z-index:5}
.scene .wizard .card .item{padding-inline:16px}
.scene .wizard .card a{padding-inline:16px!important}
.scene .wizard .card:has(a){overflow:visible}
.scene .menu a{min-height:44px}
.scene .menu{max-height:340px}
.scene .side .line a{display:flex;align-items:center;justify-content:center;min-width:44px}
.scene .editor:before{content:"";position:absolute;left:-7px;top:100px;width:14px;height:14px;background:inherit;transform:rotate(45deg)}
.scene .editor.settings:before{left:auto;right:-7px;top:286px}
.scene .editor.dock:before{left:60px;top:auto;bottom:-7px}
.scene .system{position:absolute;width:340px;padding:24px;display:flex;flex-direction:column;gap:12px;text-align:center;align-items:center}
.scene .system .btn{flex:1}
"""
m = Mock(
    "look-import-onboarding",
    "Look and import",
    {"canvas": "#eef2f2", "fg": "#202626", "muted": "#526163", "accent": "#2f6f73", "border": "#c4cecf"},
    FONT,
    CSS + css + SETTINGS_CSS,
    "2026-12-13T14:57:00Z",
    size=(960, 680),
)
flows = []
editors = {}
editor_layers = {}
windows = {}
prompts = {}
spacer = '<span class="grow"></span>'


def hit(label, to, body="", cls="", style=""):
    attrs = f'data-name="{escape(label)}" class="{cls}" style="{style}"'
    content = body or escape(label)
    if not to:
        return f"<span {attrs}>{content}</span>"
    if cls.startswith("btn"):
        content = f'<span class="{cls}">{content}</span>'
    return f'<a class="hot" href="#{to.lstrip("~")}" aria-label="{escape(label)}" data-back="{int(to.startswith("~"))}" style="{style}" data-kind="{cls}">{content}</a>'


def inert(html):
    return re.sub(r'<a class="hot([^"]*)" href="[^"]+"', r'<span class="idle\1"', html).replace("</a>", "</span>")


def screen(key, title, html, *omitted):
    if 'data-name="System prompt"' in html:
        prompts[key] = html[html.rindex('<div data-name="System prompt"'):]
    links = [
        (unescape(name), "#" + dest) + (("back",) if back == "1" else ())
        for dest, name, back in re.findall(r'href="#(\w+)" aria-label="([^"]+)" data-back="(.)"', html)
    ]
    assert all(l[1] != "#" + key for l in links)
    m.screen(
        key, title, '<div class="scene">' + html + "</div>", links + [(name, None, reason) for name, reason in omitted]
    )


def veil(to, auto=False):
    return hit("(by itself)" if auto else "Dismiss", to if auto else "~" + to, " ", "veil")


def chrome(label, target, content, style, **options):
    if target:
        return hit(label, target, content or " ", style="display:flex;" + style)
    return box(content, style, name=label)


def lights(close):
    def control(label, target, content, style):
        return chrome(label, "~" + close if label == "Close window" else None, content, style)

    return box(window_lights(control), "height:28px;align-items:center", name="Title bar")


def icon(path, size=18):
    return f'<svg width="{size}" height="{size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7"><path d="{path}"/></svg>'


mountain = icon("M2 19L10 5L14 12L17 8L23 19ZM7 11L10 12L12 9", 44)
mark = f'<div style="display:grid;place-items:center;margin:0 auto 8px;width:64px;height:64px;background:linear-gradient(145deg,#173c41,#488b86);border-radius:16px;color:#fff">{mountain}</div>'


def browser(tint="#c8dedf", dark=False, grain=5, floating=False, row="", dock=""):
    side = f'<div class="side proto" data-name="Sidebar" style="{appearance(dark)}background:{tint};'
    if floating:
        side += "position:absolute;inset:5px auto 5px 5px;height:auto;border-radius:14px;box-shadow:0 6px 30px #0003;"
    side += '">'
    if grain:
        side += f'<div style="position:absolute;inset:0;pointer-events:none;background-image:var(--noise);opacity:{grain / 100}"></div>'
    buttons = window_lights(chrome)
    for i, name in enumerate(("Toggle Sidebar", "Back", "Forward", "Reload", "More")):
        buttons += header_button(chrome, name, None, gap=8 if i else 0, reason="Navigation in B")
    side += navigation(chrome, buttons, "logbook.example")
    favorites = "".join(tile(chrome, glyph, None, glyph, reason="Favourites in A") for glyph in "⚑◈✉")
    side += box(favorites + box(style="flex:1"), "margin:0 8px;gap:8px", name="Favourites")
    side += box("⌄　Harbor" + spacer + hit("Space menu", row, "•••"), "padding:0 16px;height:44px;align-items:center", "line", "Space name")
    side += sidebar_row(chrome, "Tide tables", None, "◇")
    side += sidebar_row(chrome, "Expedition", None, "⌄")
    side += sidebar_row(chrome, "Survey notes", None, "◇", depth=1)
    side += sidebar_row(chrome, "Calendar", None, "◷")
    side += box("Clear", "justify-content:end;padding:8px 16px;font-size:11px", name="Divider")
    side += sidebar_row(chrome, "New Tab", None, "＋")
    side += sidebar_row(chrome, "Harbor log", None, "◇", selected=True)
    side += split_row(chrome, [("Forecast", "Forecast", None), ("Almanac", "Almanac", None)], -1)
    spaces = [("Dock space menu", dock, "◈", ""), ("Ridge", None, "•", "")]
    side += spacer + bottom_dock(chrome, 240, spaces, 0, library=("Library", None), add=("Add", None)) + "</div>"
    paper = '<div class="paper"><div style="color:#54726d;font-weight:600;letter-spacing:2px;font-size:11px">FIELD NOTES　 /　 07</div><div style="font:40px Georgia;margin:24px 0">Harbor log</div><div style="height:198px;border-radius:10px;overflow:hidden;background:linear-gradient(#cbdddf,#ffe6bc 62%,#83acac 63%,#2f666b)"><svg viewBox="0 0 600 204"><circle cx="444" cy="72" r="31" fill="#fff4d6"/><path fill="#557675" d="M0 48L140 88L184 68L320 120L0 132ZM600 72L470 126H600Z"/><path fill="#274b50" d="M0 77L258 128L0 138ZM600 96L480 132L600 136ZM355 140h55l-11 8h-38z"/><path fill="#fff" d="M382 83v51h-31zM386 102v32h19z"/></svg></div><div style="font:23px Georgia;margin:26px 0 12px">North pier</div>Low tide exposed the old landing just after sunrise.</div>'
    return f'<div class="line" style="width:100%;height:100%;gap:0;background:{tint}">{side}{paper}</div>'


def item(name, control="", note=""):
    return f'<div data-name="List row" class="item"><div class="grow">{name}<div class="muted" style="font-size:11px">{note}</div></div>{control}</div>'


def prefs(pane, button="", swatch="#2f6f73", available=True, default=False):
    key = "Spaces" if pane == "Harbor" else pane
    search = settings_action("⌕　Search", "!Settings in E", "find", "Search settings")
    rail = settings_rail(key, search, interactive=False)
    header = settings_header(key, hero="Harbor", sub="7 tabs · Studio") if key == "Spaces" else settings_header(key)
    if pane == "General":
        body = settings_general(default=default, import_target=button if available else None)
    elif pane == "Appearance":
        body = settings_appearance(look_target=button, look_label="Look")
    else:
        cards = settings_space("Harbor", second="Ridge", highlight=True, look_target=button,
                               swatch=swatch, look_label="Edit space look")
        body = f'<div class="compact"><div class="spacecards">{cards}</div></div>'
    return box(settings_window(rail, header, body), "border-radius:12px;overflow:hidden", name="Settings")


noise = '<svg xmlns="http://www.w3.org/2000/svg" width="120" height="120"><filter id="n"><feTurbulence type="fractalNoise" baseFrequency=".85" numOctaves="2" stitchTiles="stitch"/><feColorMatrix values="0 0 0 0 1 0 0 0 0 1 0 0 0 0 1 1.4 0 0 0 -.35"/></filter><rect width="100%" height="100%" filter="url(#n)"/></svg>'
m.css += '.scene{--noise:url("data:image/svg+xml,' + quote(noise) + '")}'


def colour(h, l):
    return f"hsl({h % 360:g} 65% {l:g}%)"


dots = []
for x in range(-140, 141, 8):
    for y in range(-140, 141, 8):
        if hypot(x, y) <= disc - 2:
            fill = colour(round(degrees(atan2(y, x))), round(5 + 90 * min(1, hypot(x, y) / handle)))
            dots.append(f'<circle cx="{170 + x}" cy="{150 + y}" r="2" fill="{fill}"/>')
field = '<svg xmlns="http://www.w3.org/2000/svg" width="340" height="300">' + "".join(dots) + "</svg>"
m.css += (
    '.scene .editor .field{position:relative;width:340px;height:300px;border-radius:10px;background-image:url("data:image/svg+xml,'
    + quote(field)
    + '")}'
)
for cls in ("veil", "tool", "chip", "point"):
    m.css = m.css.replace("." + cls + "{", f'.{cls},.scene [data-kind="{cls}"]' + "{")

chips = [
    (s, float(h), min(95, 100 * float(v) * (1 - float(a) / 2)))
    for s, h, a, v in re.findall(
        r'LookChip\(name: "(\w+)", hue: ([\d.]+), saturation: ([\d.]+), value: ([\d.]+)',
        model,
    )
]
assert len(chips) == 18
base = ((216, 50),)
two = base + ((336, 50),)
three = two + ((96, 50),)
rose = ((310, 70), (30, 70), (350, 70))
custom = ((160, 65),)
menus = ("Rename Space…", "Edit Look…", "Space Settings…", "New Folder", "Delete Space…")
other = ("Other browser controls", "Continue in the sidebar, page or Settings flow")


def menu(owner, names, targets, x, y):
    rows = "".join(
        hit(s, targets.get(s), "", style="border-top:1px solid #0002" if s in menus[3:] else "") for s in names
    )
    return (
        inert(m.screens[owner][1].removeprefix('<div class="scene">')[:-6])
        + veil(owner)
        + f'<div data-name="Menu" class="menu" style="left:{x}px;top:{y}px">{rows}</div>'
    )


def light_text(points, t):
    weights = {1: [1], 2: [0.5, 0.5], 3: [0.25, 0.5, 0.25]}[len(points)]
    samples = [hls_to_rgb(h / 360, l / 100, 0.65) for h, l in points]
    opacity = max(0, 1 - t / 100)

    def linear(v):
        return v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4

    rgb = [
        opacity * sum(v * w for v, w in zip(channel, weights, strict=True)) + (1 - opacity) * bg / 255
        for channel, bg in zip(zip(*samples, strict=True), (237, 239, 241), strict=True)
    ]
    return sum(linear(v) * w for v, w in zip(rgb, (0.2126, 0.7152, 0.0722), strict=True)) < 0.179


def paint(points, t, g, mode, floating=False, **actions):
    dark = mode == "Dark" or (mode == "Auto" and light_text(points, t))
    colors = ",".join(colour(h, l) for h, l in points)
    if len(points) == 1:
        colors += "," + colors
    white = "40,40,43" if mode == "Dark" else "237,239,241"
    mix = f"rgba({white},{min(100, t) / 100})"
    tint = f"linear-gradient({mix},{mix}),linear-gradient({colors})"
    if t > 100:
        tint = "linear-gradient(150deg,#ffffffd9,#b5cad785,#ffffffb8),linear-gradient(40deg,#8ca9ae,#f6dfc7)"
    return browser(tint, dark, g, floating, **actions)


screen("Sidebar", "Harbor", paint(base, 55, 5, "Auto", row="RowMenu", dock="DockMenu"), other)
screen("Appearance", "Theme and Look", prefs("Appearance", "Space"), other)
screen("Space", "Harbor · Look highlighted", prefs("Harbor", "SettingsLook", colour(*base[0])), other)
for entry, y in [("Row", 164), ("Dock", 420)]:
    screen(
        entry + "Menu",
        entry + " menu",
        menu("Sidebar", menus, {"Edit Look…": entry + "Look", "Space Settings…": "Space"}, 72, y),
        *((s, "Continue in sidebar") for s in (menus[0], *menus[3:])),
    )


def editor(
    key,
    title,
    points=base,
    t=55,
    g=5,
    mode="Auto",
    page=0,
    selected=0,
    origin="Row",
    close="",
    drag=False,
    tag="",
    error="",
    night=False,
    **actions,
):
    behind = browser("#edeff1", grain=0) if key == "Reset" else paint(points, t, g, mode)
    if origin == "Settings":
        behind = inert(prefs("Harbor", key, colour(*points[0])))
    if not close:
        close = key + "Saved"
        saved = prefs("Harbor", key, colour(*points[0])) if origin == "Settings" else behind
        screen(close, title + " · closed", saved, other)

    def control(name, content, cls="tool", style=""):
        return hit(name, actions.pop(name, None), content, cls, style)

    top = '<div data-name="Appearance and options" class="line">'
    for name, glyph in zip(("Auto", "Light", "Dark"), ("✧", "☼", "☾")):
        top += control(name, glyph, style="background:#3985ff40" if mode == name else "")
    top += spacer + control("Options", "•••") + "</div>"
    wheel = f'<div data-name="Colour field" class="field" style="background-color:{"#2a2a2a" if night else "white"}">'
    spokes = ""
    for i, (h, l) in enumerate(points):
        r = (l - 5) * handle / 90
        x, y = 170 + r * cos(radians(h)), 150 + r * sin(radians(h))
        spokes += f'<path d="M170 150L{x:.2f} {y:.2f}"/>'
        big = drag and selected == i
        size = 32 if big else 24
        style = f"left:{x:.2f}px;top:{y:.2f}px;width:{size}px;height:{size}px;background:{colour(h, l)};border-width:{3 if big else 2}px;z-index:1"
        if key == "Focus" and selected == i:
            style += f";outline:3px solid {RING}"
        wheel += control("Point" + str(i + 1), " ", "point", style)
    wheel += f'<svg width="340" height="300" stroke="currentColor" opacity=".3">{spokes}</svg></div>'
    counts = (
        '<div class="line">'
        + control("Remove", "−", style="height:28px;opacity:" + (".3" if len(points) == 1 else "1"))
        + control("Add", "＋", style="height:28px;opacity:" + (".3" if len(points) == 3 else "1"))
        + spacer
        + f"<small>{len(points)} of 3 colours</small></div>"
    )
    presets = '<div data-name="Preset page" class="line">' + control(
        "Previous", "‹", style=f"width:22px;height:28px;opacity:{1 if page else 0.3}"
    )
    for name, h, l in chips[page * 9 : page * 9 + 9]:
        fill = (
            colour(h, l)
            if not page
            else "linear-gradient(135deg," + ",".join(colour(h + d, l) for d in (0, -40, 40)) + ")"
        )
        presets += control(name, " ", "chip", "background:" + fill)
    presets += control("Next", "›", style=f"width:22px;height:28px;opacity:{0.3 if page else 1}") + "</div>"
    presets += (
        '<small style="text-align:center;margin-top:-6px">'
        + ("Neighbouring hues — one cohesive tint" if page else "Opposing hues — contrast at the edges")
        + "</small>"
    )
    amp = 4 * (1 - min(t, 100) / 100)
    wave = " ".join(f"{i},{20 + amp * sin(i / 5):.1f}" for i in range(175))
    stroke = "#2582e9" if t > 100 or tag.startswith("100%") else "#888"
    track = f'<div class="line" style="font-size:11px">Transparency{spacer}{tag}</div><svg width="208" height="40"><polyline points="{wave}" fill="none" stroke="currentColor" opacity=".55" stroke-width="2"/><circle cx="198" cy="20" r="9" fill="none" stroke="{stroke}" stroke-width="2"/><circle cx="{198 if t > 100 else 174 * t / 100}" cy="20" r="6" fill="currentColor"/></svg>'
    dial = f'<div style="width:56px;height:56px;border:1px solid #8887;border-radius:50%;background:radial-gradient(circle,transparent 57%,#8881 58%);box-shadow:inset 0 0 0 1px #8887;transform:rotate({g * 3.6}deg);padding:5px"><div style="height:4px;width:4px;margin:auto;border-radius:50%;background:currentColor"></div></div><small>Grain {g}%</small>'
    controls = (
        '<div data-name="Texture" class="line" style="justify-content:space-between;height:80px">'
        + control("Transparency", track, "", "width:208px")
        + control("Grain", dial, "", "display:grid;justify-items:center;gap:6px;width:80px")
        + "</div>"
    )
    assert not actions, actions
    x, y = {"Row": (245, 44), "Dock": (44, 68), "Settings": (416, 55)}[origin]
    theme = "background:#38383b;color:white" if night else "background:#f3f3f5;color:#1d1d1f"
    frame = f'<div data-name="Look editor" class="editor {origin.lower()}" style="left:{x}px;top:{y}px;{theme}">'
    contents = top + wheel + counts + presets + controls
    if error:
        contents += f'<small style="color:#c4001a">{error}</small>'
    editor_layers[key] = behind, frame, contents
    editors[key] = frame + contents + "</div>"
    screen(
        key,
        title,
        behind + veil(close) + editors[key],
        (
            "Other editor controls",
            "Sample edits only. Unlinked controls change the same Look. The colour count stays between one and three.",
        ),
    )


editor(
    "RowLook",
    "Edit from space name",
    close="Sidebar",
    **{name: "Preset" + name for name, _, _ in chips[:9]},
    Add="Two",
    Options="Options",
    Dark="Dark",
    Light="Light",
    Next="Second",
    Point1="Drag",
    Transparency="Wave",
    Grain="Half",
)
editor("DockLook", "Edit from dock", origin="Dock", close="Sidebar", Point1="DockDrag")
editor("DockDrag", "Dock · custom colour", custom, origin="Dock")
editor("SettingsLook", "Edit from swatch", origin="Settings", close="Space", Point1="Swatch")
editor("Swatch", "Updated swatch", custom, origin="Settings")
editor("Drag", "Custom colour · dragging", custom, close="Sidebar", drag=True, Point1="Custom")
editor("Custom", "Custom colour · released", custom)
editor("Light", "Light sidebar", mode="Light", Auto="RowLook", Dark="Dark")
editor("Dark", "Dark sidebar", mode="Dark", Auto="RowLook", Light="Light")
editor("Two", "Two colours", two, selected=1, Remove="RowLook", Add="Three", Orange="OrangeSplit")
editor("OrangeSplit", "Orange · opposing pair", ((208, 50), (28, 50)), selected=1)
editor("Three", "Three colours", three, selected=2, Remove="Two", Next="Analog", Point1="Focus")
editor("Focus", "Point one · keyboard focus", three, Point1="Turn")
editor("Turn", "Right arrow · five degrees", ((221, 50), (341, 50), (101, 50)), Point1="Radius")
editor("Radius", "Up arrow · six points", ((221, 54.03), (341, 54.03), (101, 54.03)))
editor(
    "Second",
    "Second page",
    page=1,
    close="Sidebar",
    Previous="RowLook",
    **{name: "Preset" + name for name, _, _ in chips[9:]},
)
for i, (name, h, l) in enumerate(chips):
    editor("Preset" + name, name + " preset", ((h, l),), page=i // 9)

editor("Analog", "Neighbouring presets", three, page=1, selected=2, Previous="Three", Rose="Rose")
editor("Rose", "Rose · three colours", rose, page=1, selected=2, Remove="Pair")
editor("Pair", "Rose · selected point removed", rose[:2], page=1, selected=1, Point2="PairDrag")
editor(
    "PairDrag",
    "Pair · drag in progress",
    ((330, 78), (50, 78)),
    page=1,
    selected=1,
    drag=True,
    close="PairSaved",
    Point2="PairDone",
)
editor("PairDone", "Pair · released", ((330, 78), (50, 78)), page=1, selected=1)
editor("Wave", "Transparency · dragging", tag="55%", close="Sidebar", Transparency="Detent")
editor("Detent", "Glass detent", t=100, tag="100% · Liquid Glass ›", close="Sidebar", Transparency="Socket")
editor("Socket", "Glass · alignment", t=101, tag="Liquid Glass", close="Sidebar", Transparency="Glass")
editor("Glass", "Glass · released", t=101, Transparency="Clear")
editor("Clear", "Back to 100%", t=100, Transparency="RowLook")
editor("Half", "Grain 50%", g=50, Grain="Full")
editor("Full", "Grain 100%", g=100, Grain="Zero")
editor("Zero", "Grain 0%", g=0, Grain="RowLook")
editor("Night", "Dark picker", three, mode="Dark", night=True, Next="NightPage")
editor("NightPage", "Dark picker · second page", three, mode="Dark", night=True, page=1, Previous="Night")
editor("Imported", "Imported radii", ((40, 45), (192, 80)), Point1="Rotated")
editor("Rotated", "Separate radii after turn", ((45, 45), (197, 80)), Point1="Aligned")
editor("Aligned", "Shared radius after adjustment", ((45, 49.03), (197, 49.03)))


def system(content, title, note, buttons):
    return (
        inert(content)
        + '<div class="veil" style="background:#12223738"></div><div data-name="System prompt" class="box system">'
        + mark
        + "<b>"
        + title
        + "</b><div>"
        + note
        + '</div><div class="line">'
        + "".join(hit(name, to, cls="btn" + (" primary" if i else "")) for i, (name, to) in enumerate(buttons))
        + "</div></div>"
    )


def look_menu(key, title, owner):
    options = {"Use for All Spaces": key + "Confirm", "Reset Look": "Reset"}
    screen(key, title, menu(owner, options, options, 415, 95))
    actions = hit("Cancel", "~" + owner, cls="btn", style=f"outline:3px solid {RING};border-radius:8px")
    actions += hit("Use for All Spaces", "Applied", cls="btn", style="color:#c4001a")
    warning = box(
        "<b>Use this Look for all spaces?</b>"
        + "<span>This replaces each space’s Look. You can’t undo this change.</span>"
        + box(actions, "gap:8px;justify-content:flex-end", name="Confirmation actions"),
        "width:332px;flex-direction:column;gap:12px;padding:16px;border-radius:12px;background:#f3f3f5;box-shadow:0 0 10px #0003",
        "overwrite", "Confirm overwrite",
    )
    prompts[key + "Confirm"] = warning
    overlay = box(warning, "position:absolute;inset:0;align-items:center;justify-content:center;background:#00000038;border-radius:16px;z-index:4")
    behind, frame, contents = editor_layers[owner]
    disabled = '<div aria-hidden="true" inert style="display:contents">' + inert(contents) + "</div>"
    screen(key + "Confirm", "Confirm overwrite · " + owner, inert(behind) + frame + disabled + overlay + "</div>")


look_menu("Options", "Apply or reset", "RowLook")

editor("Applied", "Applied to both spaces", Options="AppliedMenu")
look_menu("AppliedMenu", "Options after applying", "Applied")
editor("Reset", "Reset · no saved Look", close="Untinted", Point1="ResetDrag")
editor("ResetDrag", "First colour after reset", custom, drag=True, close="Untinted", Point1="Custom")
screen("Untinted", "Harbor · no tint", browser("#edeff1", grain=0), other)
editor("Mixed", "Partial failure", error="Couldn’t save the Look for Ridge.", Options="MixedMenu", close="Sidebar")
look_menu("MixedMenu", "Retry all spaces", "Mixed")
editor("Failure", "Restored after failure", error="Couldn’t save this Look.", close="Sidebar", Point1="Drag")


def flow(name, *rows):
    flows.append((name, [[None if cell == "." else cell for cell in row.split()] for row in rows]))


flow(
    "Open a Look",
    "Sidebar RowMenu RowLook Drag Custom CustomSaved",
    ". DockMenu DockLook DockDrag DockDragSaved",
    ". . Light LightSaved",
    ". . Dark DarkSaved",
    ". . Failure",
)
flow("Find a space", "Appearance Space SettingsLook Swatch SwatchSaved")
flow(
    "Choose colours",
    "Two Three Analog Rose Pair PairDrag PairDone PairDoneSaved",
    "TwoSaved ThreeSaved AnalogSaved RoseSaved PairSaved",
    "OrangeSplit OrangeSplitSaved",
    ". Focus Turn Radius RadiusSaved",
    ". FocusSaved TurnSaved",
    "Second",
    "Night NightPage NightPageSaved",
    "NightSaved",
    "Imported Rotated Aligned AlignedSaved",
    "ImportedSaved RotatedSaved",
)
flows.append(
    (
        "Try a preset",
        [
            ["Preset" + name, "Preset" + name + "Saved", "Preset" + nextname, "Preset" + nextname + "Saved"]
            for (name, _, _), (nextname, _, _) in zip(chips[:9], chips[9:])
        ],
    )
)
flow(
    "Adjust texture",
    "Wave Detent Socket Glass Clear",
    ". . . GlassSaved ClearSaved",
    "Half Full Zero",
    "HalfSaved FullSaved ZeroSaved",
)
flow(
    "Share a Look",
    "Options OptionsConfirm Applied AppliedMenu AppliedMenuConfirm",
    ". . AppliedSaved Reset Untinted",
    ". . Mixed MixedMenu MixedMenuConfirm",
    ". . . ResetDrag",
)
gallery = []
for name, hues, l, t, g in [
    ("Sky", [205], 75, 50, 5),
    ("Orange", [28, 208], 50, 40, 5),
    ("Violet", [275, 125, 65], 60, 40, 5),
    ("Green", [130, 90, 170], 35, 45, 10),
    ("Rose", [350, 30], 70, 55, 0),
    ("Slate", [220], 17.5, 25, 15),
]:
    ids = []
    for mode in ("Auto", "Dark"):
        k = mode + name
        ids.append(k)
        screen(k, f"{name} · {mode}", paint([(h, l) for h in hues], t, g, mode), other)
    gallery.append(ids)
screen("Floating", "Floating · Sky", paint(((205, 75),), 50, 5, "Auto", True), other)
screen("Reduced", "Reduced transparency", browser("#edeff1"), other)
flows.append(("Compare sidebars", gallery + [["Floating", "Reduced"]]))


def command(dest, back="Browser"):
    box = (
        '<div class="box" style="position:absolute;top:120px;width:600px;padding:12px"><div data-name="List row" class="item" style="font-size:20px">⌕　import</div>'
        + item("import", "Search")
    )
    if dest:
        box += hit(
            "Import from Arc…",
            dest,
            item("Import from Arc…", "Command"),
            style="display:block;background:#dfebfa;border-radius:8px",
        )
    return browser() + veil(back) + box + "</div>"


screen(
    "Browser",
    "Regular browser",
    browser().replace("logbook.example", hit("Command bar", "Command", "logbook.example")),
    other,
)
screen("General", "Import available", prefs("General", "GReading"), other)
screen("GeneralDefault", "Default browser changed", prefs("General", "GReading", default=True), other)
screen("Command", "Import command", command("CReading"), other)


screen("NoGeneral", "General without Arc", prefs("General", available=False), other)
screen("NoCommand", "Command unavailable", command(""), other)
flow("Start an import", "General GeneralDefault", "NoGeneral", "Browser Command", ". NoCommand")
choices = [(4, "Workspace"), (2, "History"), (1, "Passwords")]
summary = "2 spaces · 9 pinned tabs · 1 folder · 3 favourites · 2 looks · 1 route"
warning = "StorableKeyBindings.json could not be read."
copy = ("Copy Details", "Copies the reason without changing the window")
auto = "(by itself)"
importTitle = "Choose what comes along"
wait = '<span style="display:inline-block;border-radius:50%;border:3px solid #ccc;border-top-color:#555;width:18px;height:18px"></span>'


def report(mask, denied, destinations, unavailable, skipped):
    lines = []
    if skipped:
        lines.append(warning)
    elif mask & 4:
        lines = [
            "1 folder was open in one Arc window and closed in another. Here it follows the first window.",
            "1 route sent links to a profile. It was skipped.",
            "1 custom keyboard shortcut was not imported.",
        ]
    for i, name in enumerate(["Studio", "Home"]):
        if name == unavailable:
            lines.append(f"{name}: the destination profile is unavailable.")
            continue
        if name not in destinations:
            kinds = " and ".join(n.lower() for bit, n in choices[1:] if mask & bit)
            lines.append(f"{name}: import the workspace first to bring this profile’s {kinds}.")
            continue
        if mask & 2:
            lines.append(f"{name} history: {18 - i} added, 3 existing, 2 skipped by retention.")
        if mask & 1:
            if denied:
                lines.append(
                    "Home passwords were not read: Keychain access denied."
                    if i
                    else "Studio: Access to Arc Safe Storage was not allowed"
                )
            else:
                lines.extend(
                    [
                        f"{name} passwords: {6 - i} added, 2 existing, 1 conflict.",
                        "1 Never row skipped, 0 unreadable, 0 invalid.",
                    ]
                )
    return (
        '<div style="font-size:11px;font-weight:600;margin:16px 12px 4px">Import report</div><div data-name="Import card" class="card" style="max-height:234px;overflow:auto">'
        + "".join(
            '<div data-name="List row" class="item" style="min-height:31px;padding:6px 16px;line-height:17px">' + s + "</div>" for s in lines
        )
        + "</div>"
    )


def onboarding(p, owner):
    home = "General" if p == "G" else "Browser"
    exit = "~" + home
    bg = inert(prefs("General") if p == "G" else browser())

    def show(k, title, step, heading, note="", body="", buttons=(), advance="", close=home, extra=()):
        dots = "".join(
            f'<i style="width:8px;height:8px;border-radius:50%;background:{"#1d1d1f" if j < step else "#c8c8ce"}"></i>'
            for j in range(5)
        )
        controls = ""
        for j, (label, to) in enumerate(buttons):
            primary = j == len(buttons) - 1
            controls += hit(
                label, to, cls="btn primary" if primary else "btn", style="opacity:.35" if primary and not to else ""
            )
        centered = step == 4 or heading == "The import stopped"
        titlebar = (
            '<div style="height:28px;padding:0 14px;background:#f5f5f5;position:relative;z-index:2">'
            + lights(close)
            + '<b style="position:absolute;top:5px;left:298px">Ararat</b></div>'
        )
        card = (
            '<div data-name="Import content" class="wizard"><div style="text-align:'
            + ("center" if centered else "left")
            + '">'
            + (mark if step == 4 else "")
            + '<div data-name="Heading" class="heading">'
            + heading
            + '</div><div class="muted">'
            + note
            + "</div></div>"
            + body
            + '<div data-name="Step indicators and actions" class="footer">'
            + dots
            + spacer
            + controls
            + "</div></div>"
        )
        windows[p + k] = '<div class="box" data-name="Import window">' + titlebar + card + "</div>"
        html = bg + '<div style="position:absolute">' + windows[p + k] + "</div>"
        if advance:
            html += veil(p + advance, True)
        screen(p + k, title, html, *extra)
        return html

    def loading(key, title, step, note, to, close=home, extra=()):
        return show(
            key,
            title,
            step,
            importTitle if step == 3 else "Importing from Arc",
            body='<div class="line" style="margin-top:24px">' + wait + note + "</div>",
            advance=to,
            close=close,
            extra=extra,
        )

    def done(
        k, title, mask, denied=False, close=home, destinations=("Studio", "Home"), unavailable=None, skipped=False
    ):
        return show(
            k,
            title,
            0,
            "Your spaces are here" if mask & 4 else "Arc import complete",
            summary if mask & 4 else "",
            report(mask, denied, destinations, unavailable, skipped),
            [("Continue", "~" + close)],
            close=close,
        )

    def ask(key, title, html, accept, decline):
        screen(
            p + key,
            title,
            system(
                html,
                "Make Ararat your default browser?",
                "macOS · Example confirmation",
                [("Keep current", p + decline), ("Use Ararat", p + accept)],
            ),
        )

    def choose(key, title, mask, kind=""):
        pending = kind in ("Reading", "RepeatReading")
        prior = kind in ("Repeat", "RepeatReading")
        rows = (
            item("Arc spaces", note="Pinned tabs and folders")
            if pending or kind == "Bad"
            else item("Harbor", note="Profile Studio · 6 pinned") + item("Ridge", note="Profile Home · 3 pinned")
        )
        toggles = ""
        for bit, name in choices:
            dest = p + ("Repeat" if kind == "Repeat" else "Pick") + str(mask ^ bit)
            content = f'<span style="color:#176cd1;font-size:17px">{"☑" if mask & bit else "☐"}</span>　{name}'
            toggles += hit(
                name,
                dest if not pending and kind != "Bad" else "",
                content,
                style="display:block;height:40px;padding:8px 12px;border-bottom:1px solid #0001",
            )
            if bit == 4 and kind == "Repeat":
                toggles += (
                    '<div class="item muted" style="font-size:11px">Checking this imports your spaces again.</div>'
                )
        body = (
            '<div style="font-size:11px;font-weight:600;margin:16px 0 4px">Spaces, with their profiles</div><div class="line" style="gap:16px;align-items:flex-start"><div data-name="Space preview" class="card grow">'
            + rows
            + '</div><div class="grow"><div data-name="Import card" class="card" style="opacity:'
            + (".45" if pending else "1")
            + '">'
            + toggles
            + '</div><div class="muted" style="font-size:11px;padding:8px 12px">macOS may ask for access to Arc Safe Storage when you import passwords.</div></div></div>'
        )
        run = ("Fresh" if not prior and mask < 4 else "") + str(mask)
        target = "BadCheck" if kind == "Bad" else "Check" + run
        show(
            key,
            title,
            3,
            importTitle,
            "Workspace includes your spaces, tabs, favorites, looks and Air Traffic Control routes.",
            body,
            [
                ("Import", p + target if mask and not pending else ""),
            ],
            ("Repeat3" if prior else "Pick7") if pending else "",
            extra=(
                ("Category changes", "Enabled in Ararat. The unavailable source blocks all choices in this example."),
            )
            if kind == "Bad"
            else (),
        )

    choose("Reading", "Looking for earlier imports", 7, "Reading")
    choose("RepeatReading", "Looking for earlier imports · found", 7, "RepeatReading")
    show("Gone", "Arc removed", 3, importTitle, body=wait + " Checking for Arc", advance="Absent")
    choose("BadChoices", "No readable sidebar", 7, "Bad")
    flow("Enter from " + owner, p + "Reading " + p + "Pick7", p + "RepeatReading", p + "Gone", p + "BadChoices")

    taskrows = []
    progress = []
    hiddenrows = []

    def retain(result, label, request=True):
        def finished(key, dest, changed=False):
            row = [p + key]
            if p == "G":
                content = prefs("General", p + dest, default=changed)
            else:
                row.append(p + "Open" + dest)
                content = browser().replace("logbook.example", hit("Command bar", row[-1], "logbook.example"))
                screen(row[-1], "Reopen · " + label, command(p + dest, p + key), other)
            screen(
                p + key, "Finished while hidden · " + label + (" · default changed" if changed else ""), content, other
            )
            hiddenrows.append(row)

        finished("Finished" + result, result)
        if request:
            accepted = "Finished" + result
            if p == "G":
                accepted = "Changed" + result
                finished(accepted, "Accepted" + result, True)
            ask(
                "BackgroundAsk" + result,
                "System request without import window · " + label,
                bg,
                accepted,
                "Finished" + result,
            )
            hiddenrows[-1].insert(0, p + "BackgroundAsk" + result)

    for mask in range(7, -1, -1):
        n = str(mask)
        label = " + ".join(name for bit, name in choices if mask & bit) or "Nothing selected"
        choose("Pick" + n, label, mask)
        choose("Repeat" + n, "Repeat · " + label, mask, "Repeat")
        if mask == 0:
            taskrows.append([p + "Repeat0", p + "Pick0"])
    for mask, fresh in [(n, False) for n in range(7, 0, -1)] + [(n, True) for n in (3, 2, 1)]:
        n = ("Fresh" if fresh else "") + str(mask)
        destinations = () if fresh else ("Studio", "Home") if mask & 4 else ("Studio",)
        passwords = bool(mask & 1 and destinations)
        label = ("First · " if fresh else "Repeat · " if not mask & 4 else "") + " + ".join(
            name for bit, name in choices if mask & bit
        )
        taskrows.append(
            [None if fresh else p + "Repeat" + n, p + "Pick" + str(mask) if fresh or 4 <= mask < 7 else None]
        )
        loading(
            "Check" + n,
            "Check · " + label,
            3,
            "Checking Arc files",
            "Default" + n,
            extra=((auto, "Read failure or partial import has its own entry."),),
        )
        start = ("Work" if mask & 4 else "Data") + n
        show(
            "Default" + n,
            "Default · " + label,
            4,
            "Make Ararat your default browser?",
            "Links from other apps open in the space that Air Traffic Control picks.",
            buttons=[("Not Now", p + start), ("Set as Default", p + "Set" + start)],
        )
        taskrows[-1] += [p + "Check" + n, p + "Default" + n]
        done("Done" + n, "Report · " + label, mask, destinations=destinations)
        if passwords:
            done("Denied" + n, "Denied · " + label, mask, True, destinations=destinations)
        for flag in ("", "Set"):
            suffix = ("Set as Default" if flag else "Not Now") + " · " + label
            report_id = "Done" + n
            denied_id = "Denied" + n
            prompt = "Ask" if flag else ""
            branch = []
            if mask & 4:
                branch.append(flag + "Work" + n)
            if mask & 3:
                branch.append(flag + "Data" + n)
            for j, k in enumerate(branch):
                workspace = k == flag + "Work" + n
                note = (
                    "Importing workspace"
                    if workspace
                    else "Importing " + " and ".join(s.lower() for bit, s in choices[1:] if mask & bit)
                )
                nextkey = (
                    branch[j + 1] if j + 1 < len(branch) else flag + "Key" + n if passwords else prompt + report_id
                )
                html = loading(
                    k,
                    note + " · " + suffix,
                    5,
                    note,
                    nextkey,
                    p + "Hidden" + k,
                    ((auto, "A stopped write opens an error. Keychain may already allow access."),) if mask & 4 else (),
                )
                hidden = p + "Hidden" + k
                hiddenrows.append([hidden] + ([p + "Resume" + k] if p == "C" else []))
                resume = (
                    prefs("General", p + k)
                    if p == "G"
                    else browser().replace("logbook.example", hit("Command bar", p + "Resume" + k, "logbook.example"))
                )
                if p == "C":
                    screen(p + "Resume" + k, "Resume · " + note + " · " + suffix, command(p + k, hidden), other)
                finish = p + (
                    flag + "HiddenKey" + n if passwords else ("BackgroundAsk" if flag else "Finished") + report_id
                )
                screen(hidden, "Hidden · " + note + " · " + suffix, resume + veil(finish, True), other)
            if passwords:
                outcome = p + ("BackgroundAsk" if flag else "Finished")
                key = p + flag + "HiddenKey" + n
                screen(
                    key,
                    "Keychain while hidden · " + suffix,
                    system(
                        bg,
                        "Ararat wants to use “Arc Safe Storage” in your keychain.",
                        "macOS · Simulated access request",
                        [("Deny", outcome + denied_id), ("Allow", outcome + report_id)],
                    ),
                    ("Other system options", "Controlled by macOS"),
                )
                hiddenrows[-1].append(key)
                screen(
                    p + flag + "Key" + n,
                    "Arc Safe Storage · " + suffix,
                    system(
                        html,
                        "Ararat wants to use “Arc Safe Storage” in your keychain.",
                        "macOS · Example access request",
                        [("Deny", p + prompt + denied_id), ("Allow", p + prompt + report_id)],
                    ),
                    ("Other system options", "Controlled by macOS"),
                )

            if flag:
                for denied in [False, True] if passwords else [False]:
                    d = denied_id if denied else report_id
                    retain(d, ("Denied · " if denied else "") + label)
                    behind = m.screens[p + d][1]
                    ask(
                        "Ask" + d,
                        "System default · " + ("denied · " if denied else "") + label,
                        behind,
                        "Accepted" + d if p == "G" else d,
                        d,
                    )
                    if p == "G":
                        done(
                            "Accepted" + d,
                            "Accepted · " + ("denied · " if denied else "") + label,
                            mask,
                            denied,
                            "GeneralDefault",
                            destinations,
                        )

            row = [
                p + flag + part + n if (passwords if part == "Key" else mask & bit) else None
                for part, bit in (("Work", 4), ("Data", 3), ("Key", 1))
            ]
            for denied in [False, True] if passwords else [False]:
                d = denied_id if denied else report_id
                progress.append(
                    ([None] * 3 if denied else row)
                    + [p + "Ask" + d if flag else None, p + d if not flag else p + "Accepted" + d if p == "G" else None]
                )
    taskrows.append(taskrows.pop(0))
    done("Unavailable", "History · destination unavailable", 2, destinations=("Studio",), unavailable="Studio")
    progress.append([None, None, None, None, p + "Unavailable"])
    flows.append(("Select data in " + owner, taskrows))
    flows.append(("Import via " + owner, progress))

    def message(k, title, heading, note, reason, buttons):
        body = f'<div data-name="Import card" class="card" style="color:#c4001a;padding:16px;margin-top:20px">{reason}</div>' if reason else ""
        return show(
            k,
            title,
            3 if k in ("Absent", "Unreadable") else 0,
            heading,
            note,
            body,
            buttons,
            extra=(copy,),
        )

    skip = ("Start Without Import", exit)
    loading("BadCheck", "Check unreadable sidebar", 3, "Checking Arc files", "Unreadable")
    for missing in (False, True):
        message(
            "Absent" if missing else "Unreadable",
            "Arc not found" if missing else "Required file unavailable",
            "Arc was not found on this Mac" if missing else "Ararat couldn’t read your Arc data",
            "You can start using Ararat without importing.",
            "" if missing else "StorableSidebar.json was not found. Open Arc once, then try importing again.",
            [("Copy Details", ""), skip, ("Try Again", p + ("Check7" if not missing else "AbsentAgain"))],
        )
    loading(
        "AbsentAgain",
        "Arc available after retry",
        3,
        "Checking Arc files",
        "Reading",
        extra=((auto, "If Arc is still absent the error stays visible."),),
    )
    loading("WarnCheck", "Optional file check", 3, "Checking Arc files", "PartialDefault")

    show(
        "PartialDefault",
        "Default · available data",
        4,
        "Make Ararat your default browser?",
        "Links from other apps open in the space that Air Traffic Control picks.",
        buttons=[("Not Now", p + "PartialWork"), ("Set as Default", p + "PartialSet")],
    )
    for suffix, after, outcome in [
        ("Work", "Sibling", "FinishedSibling"),
        ("Set", "PartialAsk", "BackgroundAskSibling"),
        ("Stopped", "Stopped", "FinishedStopped"),
        ("Store", "Store", "FinishedStore"),
    ]:
        partial = suffix in ("Work", "Set")
        work = ("Partial" if partial else "Work") + suffix
        hidden = ("PartialHidden" if partial else "HiddenWork") + suffix
        resume = ("PartialCommand" if partial else "ResumeWork") + suffix
        loading(
            work,
            ("Available workspace · " if partial else "Importing workspace · ") + suffix,
            5,
            "Importing workspace",
            after,
            p + hidden,
        )
        reopen = (
            prefs("General", p + work)
            if p == "G"
            else browser().replace("logbook.example", hit("Command bar", p + resume, "logbook.example"))
        )
        if p == "C":
            screen(
                p + resume,
                ("Resume partial · " if partial else "Resume · ") + suffix,
                command(p + work, p + hidden),
                other,
            )
        screen(
            p + hidden,
            ("Partial hidden · " if partial else "Hidden · ") + suffix,
            reopen + veil(p + outcome, True),
            other,
        )
    sibling = done("Sibling", "Report · skipped file", 4, skipped=True)
    ask("PartialAsk", "Default after partial import", sibling, "AcceptedSibling" if p == "G" else "Sibling", "Sibling")
    if p == "G":
        done("AcceptedSibling", "Report · skipped file · default changed", 4, close="GeneralDefault", skipped=True)
    retain("Sibling", "Skipped file")

    for store in (False, True):
        message(
            "Store" if store else "Stopped",
            "Possible partial write" if store else "Stopped before writing",
            "The import stopped",
            ("" if store else "Nothing was imported. ") + "Nothing in Arc was changed.",
            "The workspace could not be saved." if store else "The workspace could not be imported.",
            [("Copy Details", ""), ("Close", exit) if store else skip, ("Try Again", p + "Work4")],
        )
    rows = [
        "BadCheck Unreadable",
        ". Absent AbsentAgain",
        "WarnCheck PartialDefault PartialWork . Sibling",
        ". . PartialSet PartialAsk" + (" AcceptedSibling" if p == "G" else ""),
        ". . . PartialHiddenWork" + (" PartialCommandWork" if p == "C" else ""),
        ". . . PartialHiddenSet" + (" PartialCommandSet" if p == "C" else ""),
        ". . . Stopped",
        ". . . Store",
    ]
    flow("Recover via " + owner, *[" ".join(p + x if x != "." else "." for x in row.split()) for row in rows])
    for result, label in (("Stopped", "Stopped before writing"), ("Store", "Possible partial write")):
        retain(result, label, False)
        hiddenrows[-1][:0] = [p + "Work" + result, p + "HiddenWork" + result]
        if p == "C":
            hiddenrows[-1].insert(2, p + "ResumeWork" + result)
    flows.append(("Close during import via " + owner, hiddenrows))


onboarding("G", "General")
onboarding("C", "Commands")


def check_import(prefix):
    def targets(key):
        return {label: url[1:] for label, url, *_ in m.screens[prefix + key][2] if url}

    entry = "General" if prefix == "G" else "Command"
    assert any(url == "#" + prefix + "Reading" for _, url, *_ in m.screens[entry][2])
    assert targets("Reading")[auto] == prefix + "Pick7"
    assert targets("Gone")[auto] == prefix + "Absent"
    assert targets("WarnCheck")[auto] == prefix + "PartialDefault"
    assert warning in m.screens[prefix + "Sibling"][1]
    assert all(warning not in m.screens[prefix + k][1] for k in ("WarnCheck", "PartialDefault", "PartialWork"))
    assert targets("PartialHiddenWork")[auto] == prefix + "FinishedSibling"
    for result in ("Stopped", "Store"):
        assert targets("Work" + result)["Close window"] == prefix + "HiddenWork" + result
        assert targets("HiddenWork" + result)[auto] == prefix + "Finished" + result
        key = "Finished" + result if prefix == "G" else "Open" + result
        assert prefix + result in targets(key).values()
    for result in ("Done4", "Denied7", "Sibling"):
        assert targets(result)["Continue"] == ("General" if prefix == "G" else "Browser")
    assert targets("RepeatReading")[auto] == prefix + "Repeat3"
    for number in ("1", "2", "3"):
        for path, run, skipped in (("Pick", "Fresh" + number, 2), ("Repeat", number, 1)):
            assert targets(path + number)["Import"] == prefix + "Check" + run
            assert m.screens[prefix + "Done" + run][1].count("import the workspace first") == skipped
            for flag in ("", "Set"):
                data = flag + "Data" + run
                needs_key = skipped == 1 and number != "2"
                assert ("Key" in targets(data)[auto]) == needs_key
                assert ("Key" in targets("Hidden" + data)[auto]) == needs_key
    assert targets("HiddenSetWork7")[auto] == prefix + "SetHiddenKey7"
    for response, result in (("Allow", "Done7"), ("Deny", "Denied7")):
        assert targets("SetHiddenKey7")[response] == prefix + "BackgroundAsk" + result
        assert targets("BackgroundAsk" + result)["Keep current"] == prefix + "Finished" + result
        key = "Finished" + result
        if prefix == "C":
            key = targets(key)["Command bar"][1:]
        assert prefix + result in targets(key).values()


check_import("G")
check_import("C")
captions = {k: name + " › " + m.screens[k][0] for name, rows in flows for row in rows for k in row if k}
for spec in Path(__file__).resolve().parents[1].glob("spec*.md"):
    text = spec.read_text()
    seen = set(re.findall(r"\[mock\]\(mock/index.html#(\w+)\)", text))
    todo = list(seen)
    while todo:
        for _, url, *_ in m.screens[todo.pop()][2]:
            if url and url[1:] not in seen:
                seen.add(url[1:])
                todo.append(url[1:])
    assert seen == set(captions), set(captions) - seen
    for name, key in re.findall(r"\[([^\]]+ › [^\]]+)\]\(mock/index.html#(\w+)\)", text):
        assert name == captions[key], name

tokens = {group: list(items) for group, items in SETTINGS_TOKENS.items()}
for name, label, use in (
    ("foreground", "Import text", "Heading and primary button"),
    ("secondary", "Import secondary", "Explanation"),
    ("card", "Import card", "Preview and report"),
    ("danger", "Import error", "Read or write failure"),
    ("dotOff", "Inactive step", "Unfilled step indicator"),
):
    line = next(line for line in source.splitlines() if f"let {name} = NSColor(srgbRed:" in line)
    value = "#" + "".join(re.findall(r"0x([0-9A-F]{2})", line)).lower()
    assert value in m.css or value in m.screens["GUnreadable"][1], value
    tokens["color"].append((label, value, use))
tokens["color"] += [("Look focus", RING, "Keyboard selection"), ("Glass socket", "#2582e9", "Offline sample of Color.accentColor")]
tokens["type"] += [("Import title", f"{metrics['titleSize']} pt semibold"), ("Import body", f"{metrics['bodySize']} pt regular")]
tokens["spacing"] += [(metrics[name], "Import " + name) for name in (
    "margin", "top", "bottom", "footerHeight", "gap", "titleHeight", "rowHeight", "buttonHeight", "buttonPadding", "dot", "columnGap"
)]
tokens["spacing"] += [(640, "Import width"), (480, "Import content height"), (width, "Look width"),
                      (564, "Minimum editor height"), (field_width, "Field width"), (field_height, "Field height"),
                      (24, "Colour point"), (32, "Moving point"), (26, "Preset"), (208, "Transparency control")]
tokens["radius"] += [(metrics["cardRadius"], "Import card"), (metrics["buttonRadius"], "Import button")]
tokens["radius"] += [(disc, "Colour disc"), (handle, "Handle travel")]
m.question("SQ-1", "Where should imports from Settings and the command bar start?", screens=["General", "Command", "GPick7", "CPick7"], decision="Skip Welcome and Source. Report missing Arc at selection. Retry returns to selection once Arc is available.")
m.question("SQ-2", "What happens when the import window is hidden?", screens=["GSetWork7", "GHiddenSetWork7", "GSetHiddenKey7", "GBackgroundAskDone7", "GFinishedDone7", "CResumeWork4", "CFinishedDone4"], decision="Continue importing. If requested, prompt once to set Ararat as default. Restore the result on reopening until Continue clears it.")
m.question("SQ-3", "When should Ararat report problems with optional files?", screens=["GWarnCheck", "GSibling", "GDone4"], decision="List unreadable optional files only in the final Workspace report. Skip missing optional files silently.")
m.question("SQ-4", "How should Ararat distinguish an unreadable sidebar from a missing one?", screens=["GUnreadable", "GAbsent"], decision="Keep the read error. If the sidebar is missing, suggest opening Arc once and retrying.")
m.question("SQ-5", "What happens when applying a Look to every space?", screens=["Options", "OptionsConfirm", "Applied", "Mixed"], decision="Confirm before overwriting. Cancel and Escape save nothing. Save in order and keep earlier successes if a later save fails.")

m.set_tokens(intro="Ararat Swift metrics and mock-values.json. OnboardingWindow uses 16 pt button padding (14 in U20 F-Onboarding .ob-btn). Look gradients, Glass, the Glass socket accent, noise and macOS prompts are offline samples.", **tokens)


def sheet(title, note, parts, keys, size, height):
    cells = ""
    for key in keys.split():
        caption = m.screens[key][0]
        sample = box(inert(parts[key]), f"width:{size}px", "scene sample", title + " · " + caption)
        cells += box(box(escape(caption), "font-size:13px;font-weight:600") + sample,
                     f"flex-direction:column;gap:10px;width:{size}px")
    head = box(title, "font-size:24px;font-weight:650") + box(note, "max-width:76ch;font-size:15px;line-height:1.45")
    root = box(head + box(cells, "flex-wrap:wrap;align-items:start;gap:32px"),
               f"flex-direction:column;gap:16px;padding:16px;width:{m.pw}px;box-sizing:border-box;font-family:{FONT};color:#182a2e")
    columns = m.pw // (size + 32)
    m.sheet("Parts-" + title.replace(" ", "-"), title, root, 200 + (height + 90) * ((len(keys.split()) + columns - 1) // columns))


sheet("Look editor", "The field fits between two 20 pt insets. A moving point grows around its centre. Dismissal discards the unfinished drag.",
      editors, "RowLook Two Three Drag Focus Imported Night Failure", width, 610)
sheet("Preset pages", "Nine swatches fit between the arrows. Changing pages preserves the point count and selected anchor.",
      editors, "Three Analog Rose Pair", width, 610)
sheet("Transparency and grain", "The wave flattens before the thumb enters Glass. Grain advances clockwise in five percent steps.",
      editors, "Wave Detent Socket Glass Zero Half Full", width, 610)
sheet("Shared Look", "Cancel starts focused. Cancel and Escape preserve both spaces. Closing restores the editor controls. Confirmation writes each space separately.",
      prompts, "OptionsConfirm", 332, 220)
sheet("Settings entry", "The rail stays fixed. The import card disappears when Arc is absent. Look opens the active space and highlights its swatch.",
      {k: m.screens[k][1] for k in ("General", "NoGeneral", "Appearance", "Space", "SwatchSaved")},
      "General NoGeneral Appearance Space SwatchSaved", 760, 540)
sheet("Category selection", "The two columns divide the available width after the 16 pt gap. Checking locks selection. At least one category enables Import.",
      windows, "GReading GPick7 GPick0 GRepeat3 GPick2", 640, 508)
sheet("Source errors", "The footer stays fixed while the reason explains what to repair. Retry checks the source again.",
      windows, "GAbsent GUnreadable", 640, 508)
sheet("Import progress", "The operation changes above the fixed footer. Closing hides work. Reopening shows the same operation or result.",
      windows, "GCheck7 GDefault7 GWork7 GData7", 640, 508)
sheet("System requests", "Keychain access may interrupt browser data. The default request follows completion once, even with the window hidden.",
      prompts, "GKey7 GAskDone7", 340, 360)
sheet("Import report", "The summary counts this workspace import. The card scrolls independently of Continue. A stopped write changes the exit action.",
      windows, "GDone7 GDenied7 GDone4 GSibling GUnavailable GStopped GStore", 640, 508)

m.build(flows, __file__)
