import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
UI = ROOT / "macos/Sources/AraratUI"
values = json.loads((ROOT / "docs/research/mock-values.json").read_text())
metrics = {k: float(v) for k, v in re.findall(r"static let (\w+): CGFloat = ([\d.]+)", (UI / "SidebarState.swift").read_text())}
for entry in values:
    key = entry["swift"]
    if key.startswith("SidebarMetrics.") and key != "SidebarMetrics.spaceChevronSize":
        name, *offset = key.split(".")[1].split(" + ")
        if name in metrics:
            assert metrics[name] + sum(map(float, offset)) == entry["expected"], key

def dimension(file, name):
    source=(UI / (file+".swift")).read_text()
    return int(re.search(r"let "+name+r": CGFloat = (\d+)",source)[1])

def metric(name):
    return metrics[name]

def color(key, source):
    line = next(line for line in source.read_text().splitlines() if "static let "+key.split(".")[1]+" =" in line)
    rgb = [int(n) for n in re.findall(r"(\d+)(?:\.0)? / 255", line)]
    channels = [v["expected"] for v in values if v["swift"] == key]
    assert channels and all(rgb == [round(c * 255) for c in item[:3]] for item in channels), key
    return "#" + bytes(rgb).hex()

RAIL = int(metric("archiveRailContentWidth")+metric("archiveRailDividerWidth"))
LIBRARY = RAIL + int(metric("archiveListWidth"))
PAGE_RESERVE = dimension("SidebarContainerView","minimumPageWidth") + int(metric("cardInset"))
PAGE_BUTTON = dimension("URLFieldButton","height")
TEAL = color("SpaceAccent.teal", UI.parent / "AraratKit/SpaceAccent.swift")
DARK = color("SidebarPanelView.defaultDarkBackground", UI / "SidebarPanelView.swift")
FONT = "-apple-system,BlinkMacSystemFont,'SF Pro Text',system-ui,sans-serif"
R = metric("cornerRadius")
TILE = 47
GAP = 8
HEADER_RADIUS = 4
RING = "#488dda"
TOGGLE_WIDTH = 232
RELOAD_WIDTH = 200
header_source = (UI / "SidebarHeaderView.swift").read_text()
assert f"sidebar.isHidden = bounds.width < {TOGGLE_WIDTH}" in header_source
assert f"reload.isHidden = bounds.width < {RELOAD_WIDTH}" in header_source
CHEVRON = int(metric("spaceChevronSize"))
assert CHEVRON == 16
MENU_INSET = 5
OPTION_RADIUS = 5
MENU_RADIUS = 10
assert MENU_RADIUS == MENU_INSET + OPTION_RADIUS
assert metric("unreadDotSize") == 10 - 2 * 1.5
assert f"button.layer?.cornerRadius = {HEADER_RADIUS}" in header_source
assert f"heightAnchor.constraint(equalToConstant: {TILE})" in (UI / "SidebarRowView.swift").read_text()

def favorite_columns(width):
    capacity = (width - GAP) / (TILE + GAP)
    return int(min(4, max(2, capacity)))

assert [favorite_columns(w) for w in [164, 172.99, 173, 178, 227.99, 228, 240, 500]] == [2, 2, 3, 3, 3, 4, 4, 4]
PITCH = metric("rowHeight")
FILL = metric("rowFillHeight")

LIGHT = "#d6dde0"
LABEL = ("#1d1d1f", "#ebebeb")
QUIET = ("#435158", "#c3beca")
FIELD = ("rgba(255,255,255,0.55)", "rgba(255,255,255,0.1)")
TILES = ("rgba(0,0,0,0.08)", "rgba(255,255,255,0.08)")
PRESS = "rgba(0,0,0,0.18)"

TOKENS = dict(
    color=[
        ("Accent",TEAL,"SpaceAccent.teal fallback · unread and Library"),
        ("Dark panel",DARK,"SidebarPanelView.defaultDarkBackground"),
        ("Light panel",LIGHT,"Sample light Look"),
        ("Label light",LABEL[0],"Primary text on light"),
        ("Label dark",LABEL[1],"Primary text on dark"),
        ("Quiet light",QUIET[0],"Secondary text on light"),
        ("Quiet dark",QUIET[1],"Secondary text on dark"),
        ("Field light",FIELD[0],"URL and active space"),
        ("Field dark",FIELD[1],"URL and active space"),
        ("Tile light",TILES[0],"All tile states and header hover"),
        ("Tile dark",TILES[1],"All tile states and dark row hover"),
        ("Header press",PRESS,"Pressed page command"),
        ("Selected light","#ffffff","Selected row or pane"),
        ("Selected dark",f"rgba(255,255,255,{metric('rowSelectedFillAlphaDark')})","Selected or pressed row in dark"),
        ("Hover light",f"rgba(0,0,0,{metric('rowHoverFillAlphaLight')})","Row hover"),
        ("Press light",f"rgba(0,0,0,{metric('rowPressedFillAlphaLight')})","Row press"),
    ],
    type=[("Dock","15 pt regular / bold"),("Space name","14 pt medium"),("Tab title","14 pt regular"),
          ("URL host","13 pt regular"),("Split title",f"{metric('splitSegmentTitleSize'):g} pt regular"),("Media heading","12 pt medium"),
          ("Empty folder",f"{metric('secondaryFontSize'):g} pt regular"),("Clear","11 pt medium"),
          ("Tile initial","11 pt semibold"),("Away host","11 pt regular"),("Rename hint","10 pt regular")],
    spacing=[(metric("splitSegmentGap"),"Split gap"),(4,"More trailing"),(GAP,"Tile gap"),(GAP,"Sidebar inset"),
             (metric("rowIconInset"),"Row icon inset"),(12,"Header top"),(16,"Folder indent"),
             (CHEVRON,"Disclosure size"),(FILL,"Row fill height"),(PITCH,"Row pitch"),(TILE,"Tile height")],
    radius=[(0,"Docked panel"),(HEADER_RADIUS,"Header button"),(metric("splitSegmentRadius"),"Inner split"),
            (4,"Row close"),(5,"Tile glyph"),(6,"Dock cell"),(6,"Clear button"),(8,"Media card"),
            (R,"URL field"),(R,"Tile"),(R,"Row and outer split")])

TOAST_HEIGHT=dimension("SidebarContainerView","height")
LINK_SIZE=dimension("SidebarContainerView","linkIconSize")
toast_source=(UI/"SidebarContainerView.swift").read_text()
TOAST_RADIUS=int(re.search(r"toast\.layer\?\.cornerRadius = (\d+)",toast_source)[1])
toast_alpha=re.search(r"toast\.layer\?\.backgroundColor = NSColor.black.withAlphaComponent\(([\d.]+)\)",toast_source)[1]
assert (TOAST_HEIGHT,LINK_SIZE,TOAST_RADIUS,toast_alpha)==(40,14,8,"0.85")
TOAST_FILL=f"rgba(0,0,0,{toast_alpha})"
TOAST_TOKENS={key:list(items) for key,items in TOKENS.items()}
TOAST_TOKENS["color"].append(("Copy toast",TOAST_FILL,"SidebarContainerView"))
TOAST_TOKENS["spacing"] += [(TOAST_HEIGHT,"Toast height"),(LINK_SIZE,"Link icon")]
TOAST_TOKENS["radius"].append((TOAST_RADIUS,"Regular toast"))
TOAST_TOKENS["type"].append(("Toast","13 pt medium"))


SETTINGS_PANES = re.findall(
    r'SettingsPane\(id: \.\w+, title: "(.*?)", icon: ".*?",\s*subtitle: (".*?"|SettingsModel.airTrafficSubtitle),\s*page: \.\w+',
    (UI / "SettingsPane.swift").read_text(),
)
SETTINGS_COUNT = len(SETTINGS_PANES)
assert SETTINGS_COUNT == 14


def settings_tokens():
    window = UI / "SettingsWindow.swift"
    source = window.read_text()
    metrics = {k: int(v) for k, v in re.findall(r"static let (\w+): CGFloat = (\d+)", (UI / "SettingsGroupCard.swift").read_text())}
    for entry in values:
        key = entry["swift"]
        if key.startswith("SettingsMetrics."):
            assert metrics[key.split(".")[1]] == entry["expected"], key
    assert metrics["cardRadius"] == metrics["hitInset"] + metrics["hitRadius"]
    tokens = {key: [] for key in TOKENS}
    for name, value in metrics.items():
        tokens["radius" if name.endswith("Radius") else "spacing"].append((value, "Settings " + name))

    themes = [dict(accent=TEAL, sub="#595959", ink="#ffffff"), dict(accent=color("SettingsColor.darkAccent", window), sub="#c0c0c0", ink="#152627")]
    for key, light, dark in re.findall(r"static let (\w+) = grey\((\d+), (\d+)\)", source):
        for theme, channel in zip(themes, (light, dark)):
            theme[key] = "#" + f"{int(channel):02x}" * 3
    for theme, rgb in zip(reversed(themes), re.findall(r"srgbRed: 0x(\w+) / 255, green: 0x(\w+) / 255, blue: 0x(\w+) / 255", source), strict=True):
        theme["destructive"] = "#" + "".join(rgb).lower()
    for theme, mode in zip(themes, ("light", "dark")):
        for name, value in theme.items():
            origin = "Offline sample" if name in ("sub", "ink") else "SpaceAccent.teal" if name == "accent" and mode == "light" else "SettingsColor"
            tokens["color"].append((f"Settings {name} {mode}", value, origin))
    pane = source.split("private var paneList: some View {")[1].split("private var resultList")[0]
    header = source.split("var header: some View {")[1].split('.id("header")')[0]
    metrics["paneHeight"] = int(re.search(r"padding\(\.horizontal, 8\)\.frame\(height: (\d+)", pane)[1])
    metrics["paneRadius"] = int(re.search(r"RoundedRectangle\(cornerRadius: (\d+)", pane)[1])
    title = re.search(r"\.font\(model.page == .about \? .system\(size: (\d+), weight: .bold\) : (\.\w+\.bold\(\))\)", header)
    metrics["aboutTitle"] = int(title[1])
    metrics["titleSize"] = {".title.bold()": 22}[title[2]]
    assert (title[2], metrics["titleSize"]) == (".title.bold()", 22)
    assert (metrics["paneHeight"], metrics["paneRadius"], metrics["aboutTitle"]) == (26, 6, 26)
    for layout in ("width: 180", "height: 32", "width: 38, height: 36", "height: 56", "minHeight: 54", "cornerRadius: 7"):
        assert layout in source, layout
    tokens["type"] += [
        ("Settings title", f"{metrics['titleSize']} pt bold · SwiftUI {title[2]}"),
        ("About title", f"{metrics['aboutTitle']} pt bold"),
        ("Settings row", "13 pt regular"), ("Settings caption", "12 pt regular"), ("Settings heading", "12 pt semibold"),
    ]
    tokens["spacing"] += [
        (SETTINGS_COUNT, "Settings panes (count)"), (180, "Settings rail"), (metrics["paneHeight"], "Settings pane row"),
        (32, "Settings search"), (38, "History button width"), (36, "History button height"),
        (56, "Settings icon"), (54, "Settings row"),
    ]
    tokens["radius"] += [(metrics["paneRadius"], "Settings selection"), (7, "Settings space tile")]
    tokens["color"] += [("Switch off", "#898989", "Offline sample"), ("Paper surround", "#dcecea", "Offline sample"),
                        ("Paper text", "#425457", "Offline sample")]
    return metrics, themes, tokens


SETTINGS_METRICS, SETTINGS_THEMES, SETTINGS_TOKENS = settings_tokens()
