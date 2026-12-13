import re, sys
from pathlib import Path

sys.path.insert(0, str(next(p for p in Path(__file__).resolve().parents if (p / ".specify").is_dir())
                       / ".specify/extensions/screen-flow/scripts/python"))
from screen_flow import Mock

import json
from html import escape

ROOT = Path(__file__).resolve().parents[3]
UI = ROOT / "macos/Sources/AraratUI"
values = json.loads((ROOT / "docs/research/mock-values.json").read_text())
metrics = {k: float(v) for k, v in re.findall(r"static let (\w+): CGFloat = ([\d.]+)", (UI / "SidebarState.swift").read_text())}
for entry in values:
    key = entry["swift"]
    if key.startswith("SidebarMetrics.") and key != "SidebarMetrics.spaceChevronSize":
        name, *offset = key.split(".")[1].split(" + ")
        if name in metrics:
            assert metrics[name] + sum(map(float, offset)) == entry["expected"], key

def metric(name):
    return metrics[name]

def color(key, source):
    line = next(line for line in source.read_text().splitlines() if "static let "+key.split(".")[1]+" =" in line)
    rgb = [int(n) for n in re.findall(r"(\d+)(?:\.0)? / 255", line)]
    channels = [v["expected"] for v in values if v["swift"] == key]
    assert channels and all(rgb == [round(c * 255) for c in item[:3]] for item in channels), key
    return "#" + bytes(rgb).hex()

TEAL = color("SpaceAccent.teal", UI.parent / "AraratKit/SpaceAccent.swift")
DARK = color("SidebarPanelView.defaultDarkBackground", UI / "SidebarPanelView.swift")
FONT = "-apple-system,BlinkMacSystemFont,'SF Pro Text',system-ui,sans-serif"
R = metric("cornerRadius")
TILE = 47
GAP = 8
HEADER_RADIUS = 4
CHEVRON = int(metric("spaceChevronSize"))
assert CHEVRON == 16
MENU_INSET = 5
OPTION_RADIUS = 5
MENU_RADIUS = 10
assert MENU_RADIUS == MENU_INSET + OPTION_RADIUS
assert metric("unreadDotSize") == 10 - 2 * 1.5
assert f"button.layer?.cornerRadius = {HEADER_RADIUS}" in (UI / "SidebarHeaderView.swift").read_text()
assert f"heightAnchor.constraint(equalToConstant: {TILE})" in (UI / "SidebarRowView.swift").read_text()

def favorite_columns(width):
    return 4 if width >= 5 * GAP + 4 * TILE else 2

assert [favorite_columns(w) for w in [164, 173, 178, 227.99, 228, 240, 500]] == [2, 2, 2, 2, 4, 4, 4]
PITCH = metric("rowHeight")
FILL = metric("rowFillHeight")
CSS = """
body{margin:0}
a.hot{color:inherit;text-decoration:none;position:relative}
a.hot:focus-visible{outline:3px solid #158a95;outline-offset:1px}
.proto,.proto *{box-sizing:border-box;flex-shrink:0}
.proto{font-size:14px;line-height:1.2}
.proto svg{display:block}
.proto .text{min-width:0;white-space:nowrap;text-overflow:ellipsis;overflow:hidden;flex:1}
.proto a.hot:not([data-kind="tile"]):hover{filter:brightness(.92);box-shadow:inset 0 0 0 1px currentColor}
.proto a.hot:not([aria-label="Dismiss"]):not([aria-label="(by itself)"]):before{content:"";position:absolute;left:50%;top:50%;transform:translate(-50%,-50%);min-width:44px;min-height:44px;width:100%;height:100%;z-index:-1}
.proto a.hot{isolation:isolate}
.proto a.hot[data-kind="action"]:hover{background:var(--over)}
.proto a.hot[data-kind="option"]:hover{background:#2f6f73;color:white}
.proto .marker{font-size:11px;font-weight:650;letter-spacing:1.3px}
"""
m = Mock("sidebar", "Ararat sidebar", dict(canvas="#f1f3f3", fg="#182a2e", muted="#495d61",
         accent=TEAL, border="#c4cecf"), FONT, CSS, "2026-12-13T10:34:00Z", size=(748, 688))

def box(content="", style="", cls="", name=""):
    layer = f' data-name="{escape(name)}"' if name else ""
    return f'<div{layer} class="{cls}" style="display:flex;{style}">{content}</div>'

def text(label, style=""):
    return f'<span class="text" style="{style}">{escape(label)}</span>'

paths = {
    "Back": "M15 5l-7 7 7 7", "Forward": "M9 5l7 7-7 7", "Down": "M5 9l7 7 7-7",
    "Reload": "M19 9a8 8 0 1 0 .5 5M19 3v6h-6", "Stop": "M6 6l12 12M6 18L18 6",
    "Toggle Sidebar": "M2 4h20v16H2zM9 4v16M5 8h1M5 12h1",
    "Copy Link": "M10 14l4-4M7 12l-2 2a4 4 0 0 0 6 6l3-3M10 7l3-3a4 4 0 0 1 6 6l-2 2",
    "Site controls": "M3 7h4m5 0h9M3 17h10m5 0h3M7 7a2.5 2.5 0 1 0 5 0 2.5 2.5 0 1 0-5 0M13 17a2.5 2.5 0 1 0 5 0 2.5 2.5 0 1 0-5 0",
    "Library": "M3 4h4v16H3zM10 4v16M14 5l4-1 4 15-4 1z", "Add": "M12 3v18M3 12h18",
    "Close": "M5 12h14", "Folder": "M2 6h8l2 2h10v12H2z",
    "Open": "M2 19V5h8l2 2h9v3M2 19l4-9h17l-4 9z",
    "Globe": "M2 12a10 10 0 1 0 20 0 10 10 0 1 0-20 0M2 12h20M12 2q-9 10 0 20 9-10 0-20",
    "Warning": "M12 2L1 21h22zM12 9v5m0 3v.2", "Loading": "M12 2a10 10 0 1 1-10 10",
    "Audio": "M2 9h4l6-5v16l-6-5H2zM16 8q4 4 0 8M19 5q7 7 0 14",
    "Muted": "M2 9h4l6-5v16l-6-5H2zM3 2l18 20",
    "More": "M4 12h.1M12 12h.1M20 12h.1",
    "Peak": "M2 18l7-12 6 10 3-5 5 7z", "Wave": "M2 9q5-6 10 0t10 0M2 15q5-6 10 0t10 0",
    "Leaf": "M4 20L16 8M6 18Q1 5 21 3q0 18-15 15",
    "Book": "M5 4h14v16H5zM9 4v16M12 9h4",
    "Sun": "M4 12a8 8 0 1 0 16 0 8 8 0 1 0-16 0M4 12h16",
}

def icon(name, size=16):
    weight = 4 if name == "More" else 2
    return f'<svg data-name="{escape(name)}" aria-hidden="true" width="{size}" height="{size}" viewBox="0 0 24 24"><path d="{paths[name]}" stroke="currentColor" stroke-width="{weight}" fill="none" stroke-linecap="round" stroke-linejoin="round"/></svg>'

center = "align-items:center;justify-content:center;"
column = "flex-direction:column;"
def badge(i):
    bg = ["#326c70", "#9c563c", "#476441", "#495a91", "#805077"][i % 5]
    return box(icon(["Peak","Wave","Leaf","Book","Sun"][i % 5], 14), center+f"background:{bg};color:white;width:16px;height:16px;border-radius:5px")

flows = [
    ("Resize the sidebar", [["Home","Wide","Max"],["Min","W178","Extensions"],["W199","W200","Dark"],["W231","W232"],["HomeMenu","HomeLoading"],["MinMenu","MinLoading"],["W199Menu","W199Loading"]]),
    ("Navigate a page", [["Header","Loading","Loaded"],["Tip","Keys","History"],["More","BusyMenu","Stopped"],["NarrowKey","NarrowMenu","DataMenu"],["Focus","Data"]]),
    ("Open favourites", [["Tiles","TileLoading","TileRead"],["One","TileMenu","TileRename"],["Three","TileHover","TilePress"],["Eight","TileFocus"]]),
    ("Manage tabs", [["Rows","Hover","Pressed","Selected","Archived"],["Media","Paused","Quiet","Source"],["Audio","Muted","CloseKey","PinHover","Unloaded"],["Crashed","Retry","Away","Hint","PinRename"],["RowMenu","PinMenu","OffHover","Removed","Read"]]),
    ("Focus a pane", [["Split","Right"],["Triple","Middle","Third"],["SplitDark","Globe"],["BayLoading","ReefLoading"]]),
    ("Organize folders", [["Folder","FolderPress","Nested","Child","Retained"],["FolderHover","FolderMenu","FolderRename","EmptyFolder","NewFolder"]]),
    ("Clear Today", [["Today","ClearPress","Cleared","Restored"],["ClearHover","NoPins","Empty","HiddenEmpty"],["Hidden","HiddenPins","HiddenToday","NewHover"],["NewPress","NewFocus","ClearFocus"],["EmptyMenu","HiddenEmptyMenu"]]),
    ("Switch spaces", [["Dock","DockPress","Other"],["Dense","DenseDark","Single"],["Plus","Library","DockHover"],["DockFocus","Progress"]]),
    ("Manage a space", [["Space","SpaceHover","Collapsed","Kept"],["Long","SpaceMenu","SpaceRename","Renamed"],["SingleSpace","SingleMenu"],["Icon","Context","SpacePress","CollapsedHover"]])
]
widths = dict(Home=int(metric("defaultWidth")), Min=int(metric("minimumWidth")), Max=int(metric("maximumWidth")),
              NarrowKey=173, NarrowMenu=173, One=173, Eight=240, Triple=320, Middle=320, Third=320)
widths.update({f"W{w}":w for w in [178,199,200,231,232]})
notes = {
    "Home":"SQ-1 · Default 173 pt. Two columns under SQ-3.",
    "Wide":"SQ-1 · The 240 pt reference width. Drag the edge to resize.",
    "Max":"SQ-2 · Keep the first control at x 80 pt and More 4 pt from the right.",
    "More":"SQ-2 · Keep the current 4 pt radius on the pressed button.",
    "W178":"SQ-3 · Two 77 pt tiles per row at 178 pt. The app still shows three columns.",
    "Three":"SQ-3 · Three 50 pt tiles. The fourth slot stays empty.",
    "One":"SQ-3 · One 74.5 pt tile in the first of two slots.",
    "Empty":"SQ-4 · An empty grid leaves just 8 pt below the field.",
    "TileLoading":"SQ-4 · The 16 pt image stays inside its 20 pt box.",
    "TileRead":"SQ-5 · All tiles use label colour at 8%. The host changes without a selection border.",
    "Globe":"SQ-6 · Saved image on the left. A globe replaces the missing image on the right.",
    "Tiles":"SQ-6 · Herbs has no image. Its tile shows H.",
    "Rows":"SQ-7 · One selection. Multiple selection is deferred.",
    "OffHover":"Archive Tab removes the unloaded pin.",
    "Hidden":"SQ-9 · Use ⌘T. The bottom + creates a folder or space.",
    "Plus":"SQ-9 · New Space comes first. No New Tab action.",
    "Dense":"SQ-10 · Only the open space keeps its letter. White at 55%.",
    "DenseDark":"SQ-10 · Normal label colour on white at 10%.",
    "Icon":"SQ-11 · Show the space’s icon when set.",
    "SpaceHover":"SQ-11 · 16 pt chevron control. The row stays unfilled.",
    "Dock":"SQ-12 · A 24 pt fill sits between 32 pt buttons.",
    "Header":"SQ-2 · 4 pt radius. The docked panel has square corners. Buttons start 80 pt from the left.",
    "Extensions":"The field cannot keep 64 pt for the host. All actions move below it.",
    "Crashed":"SQ-6 · Warning at 45%. Increase text contrast as needed.",
    "Data":"Site actions are unavailable for this address.",
    "Kept":"The active pin stays visible when the group closes.",
    "Library":"Library selected. Its contents belong to the Library flow.",
    "Progress":"An active download adds a progress ring to Library.",
    "NewPress":"Release opens the command bar in New Tab mode.",
    "Retained":"The selected page stays when its parent closes.",
    "Restored":"Unchanged entries return in order, unloaded.",
    "NarrowKey":"⌘R highlights More because Reload is hidden.",
}
menus = {
    "More":"Header", "BusyMenu":"Loading", "DataMenu":"Data", "NarrowMenu":"NarrowKey",
    "Plus":"Dock", "SpaceMenu":"SpaceHover", "Context":"Icon", "FolderMenu":"FolderHover",
    "TileMenu":"Tiles", "PinMenu":"PinHover", "RowMenu":"Rows"
}
for base in ["Home","Min","W199","Empty","HiddenEmpty"]:
    menus[base+"Menu"]=base
menus["SingleMenu"]="SingleSpace"
reloads={"Home":"HomeLoading","Min":"MinLoading","W199":"W199Loading","Split":"BayLoading","Right":"ReefLoading"}
loading_base={v:k for k,v in reloads.items()}
widths.update({dest:widths.get(src,240) for src,dest in reloads.items()})
auto = dict(**loading_base, TileLoading="TileRead", Retry="Loaded", Keys="History", Pressed="Selected", ClearPress="Cleared",
            FolderPress="Nested", DockPress="Other", TilePress="TileLoading")
titles = dict(Home="Default width", Min="Minimum width", Max="Maximum width", Wide="Reference width",
              W199="Reload hidden", W200="Reload visible", W231="Toggle hidden", W232="Toggle visible",
              W178="Two columns", More="Page menu", DataMenu="Site actions disabled", BusyMenu="Menu while loading",
              OffHover="Archive a saved pin", Keys="⌘[ held", Tip="Back tooltip", Kept="Current pin retained",
              ClearPress="Clear pressed", NewPress="New Tab pressed", Hidden="New Tab hidden", HiddenPins="Only pins",
              HiddenToday="Only Today", HiddenEmpty="Name only", Plus="Creation menu", Space="Pins expanded",
              Context="Context menu", Right="Right pane", Third="Third pane", Other="Garden space",
              Read="Unread mark cleared", Eight="Eight favourites", Three="Three favourites", One="First favourite",
              TileRead="Favourite open", Folder="Closed folder", Rows="Today and pins", Dense="Twelve spaces",
              Single="One space", Icon="Custom space icon", Globe="Unloaded split", Away="Away from saved page",
              Hint="Rename hint", Dock="Five spaces", Header="Page controls", PinHover="Close loaded pin")
allowed = {
    "Header":{"Loading","More","History"}, "Loading":{"Stopped","BusyMenu","Loaded"}, "History":{"Header"},
    "Tip":{"History"}, "NarrowKey":{"NarrowMenu"}, "Data":{"DataMenu"}, "Stopped":{"Loading"}, "Loaded":{"Loading"},
    "Tiles":{"TileLoading"}, "TileHover":{"TilePress"}, "TileRename":{"Tiles"},
    "Rows":{"Hover","Read"}, "Hover":{"Pressed","Archived"}, "Selected":{"Archived"}, "CloseKey":{"Archived"},
    "Audio":{"Muted"}, "Muted":{"Audio"}, "Media":{"Quiet","Paused","Source"}, "Paused":{"Media","Source"},
    "Quiet":{"Media","Source"}, "PinHover":{"Unloaded"}, "OffHover":{"Removed"}, "Hint":{"PinRename"},
    "Crashed":{"Retry"}, "Split":{"Right","BayLoading"}, "Right":{"Split","ReefLoading"},
    "Triple":{"Middle","Third"}, "Middle":{"Triple","Third"}, "Third":{"Triple","Middle"},
    "Folder":{"FolderPress"}, "FolderHover":{"FolderPress"}, "Nested":{"Child","Folder"},
    "Child":{"Retained"}, "Retained":{"Child"}, "FolderRename":{"Folder"},
    "Today":{"ClearPress"}, "ClearHover":{"ClearPress"}, "Cleared":{"Restored"}, "NewHover":{"NewPress"},
    "Dock":{"Other","DockPress","Plus","Library"}, "Other":{"Dock"}, "DockHover":{"DockPress"},
    "Space":{"Collapsed"}, "SpaceHover":{"SpaceMenu","Collapsed"}, "Collapsed":{"Space"}, "SpaceRename":{"Renamed"},
    "SingleSpace":{"SingleMenu"}, "Empty":{"EmptyMenu"}, "HiddenEmpty":{"HiddenEmptyMenu"},
    "Home":{"HomeMenu"}, "Min":{"MinMenu"}, "W199":{"W199Menu"},
}
for _, grid in flows:
    for line in grid:
        for state in line:
            titles.setdefault(state, re.sub(r"([a-z])([A-Z])", r"\1 \2", state).capitalize())

gestures={
    ("Icon","Toggle pins"):("right-click","Context"),
    ("Tiles","Atlas"):("right-click","TileMenu"),
    ("PinHover","Field log"):("right-click","PinMenu"),
    ("Space","Toggle pins"):("hover","SpaceHover"),
    ("Collapsed","Toggle pins"):("hover","CollapsedHover"),
    ("SpaceHover","Toggle pins"):("press","SpacePress"),
    ("CollapsedHover","Toggle pins"):("release","Space"),
    ("Selected","Tide times"):("⌘W held","CloseKey"),
    ("Unloaded","Field log"):("hover","OffHover"),
    ("Hint","Field log"):("double-click","PinRename"),
    ("TileHover","Atlas"):("press","TilePress"),
    ("TileFocus","Atlas"):("hover","TileHover"),
    ("TileRename","Atlas"):("Return","Tiles"),
    ("Folder","Surveys"):("hover","FolderHover"),
    ("Rows","Tide times"):("hover","Hover"),
    ("Rows","Field log"):("select and hover","PinHover"),
    ("Header","Back"):("hover","Tip"),
    ("Tip","Back"):("⌘[ held","Keys"),
    ("Header","Toggle Sidebar"):("Tab focus","Focus"),
    ("Focus","Reload"):("press","Loading"),
    ("Today","Clear Today"):("hover","ClearHover"),
    ("ClearHover","Clear Today"):("press","ClearPress"),
    ("ClearFocus","Clear Today"):("press","ClearPress"),
    ("Today","New Tab"):("hover","NewHover"),
    ("NewHover","New Tab"):("Tab focus","NewFocus"),
    ("NewFocus","New Tab"):("press","NewPress"),
    ("Dock","Space G"):("hover","DockHover"),
    ("DockHover","Space G"):("Tab focus","DockFocus"),
    ("DockFocus","Space G"):("press","DockPress"),
}
resize=["Min","Home","W178","W199","W200","W231","W232","Wide","Max"]
auto["SpacePress"]="Collapsed"
context_actions={
    ("Rows","Tide times"):"RowMenu",
    ("FolderHover","Surveys"):"FolderMenu",
}

def control(label, target, body, style="", back=False, reason="Outside this sidebar example", cls="action"):
    if locked:
        return box(body, style, name=label)
    context=context_actions.get((state,label))
    original=label
    if (state,label) in gestures:
        action,target=gestures[state,label]
        label+=" ("+action+")"
    elif target and state not in menus and label != "(by itself)" and target not in allowed.get(state,()):
        reason="See "+titles[target]+" in its own example"
        target=None
    if not target or target == state:
        links.append((label, None, reason if target != state else "Already active"))
        return box(body, style, name=label)
    links.append((label, "#"+target, "back") if back else (label, "#"+target))
    event = f""" oncontextmenu="location.hash='{target}';return false" """ if "(right-click)" in label else ""
    if context:
        event=f""" oncontextmenu="location.hash='{context}';return false" """
    anchor=f'<a class="hot" data-name="{escape(original)}"{event} href="#{target}" data-kind="{cls}" aria-label="{escape(label)}" style="display:flex;{style}">{body}</a>'

    if not context:
        return anchor
    caption=original+" (right-click)"
    links.append((caption,"#"+context))
    touch=f'<a class="hot" href="#{context}" aria-label="{caption}" {event} style="position:absolute;top:0;right:0;height:100%;width:44px"></a>'
    return box(anchor+touch,"position:relative;flex:1;min-width:0")

def header(s, w, host):
    lights = "".join(box("",f"background:{c};width:14px;height:14px;border-radius:50%;border:1px solid #0001") for c in ["#fe6058","#ffbe30","#29c842"])
    if not locked:
        links.extend((label,None,"Window controls belong to B") for label in ["Close window","Minimize","Zoom window"])
    buttons = box(lights,"gap:9px;width:80px;padding-left:12.5px",name="Window controls")
    busy = s in ("Loading","Retry","TileLoading") or state in loading_base
    items = []
    if w >= 232:
        items.append(("Toggle Sidebar",None))
    items += [("Back","History" if s!="History" else None),("Forward","Header" if s=="History" else None)]
    if w >= 200:
        items.append(("Stop","Stopped") if busy else ("Reload","Retry" if s=="Crashed" else reloads.get(s,"Loading")))
    items.append(("More",s+"Menu" if s+"Menu" in menus else {"Loading":"BusyMenu","Data":"DataMenu","NarrowKey":"NarrowMenu"}.get(s,"More")))
    for label,target in items:
        style = center+f"width:24px;height:24px;border-radius:{HEADER_RADIUS}px;margin-top:1px;"+("z-index:2;" if s=="Loading" else "")
        if label=="More":
            style+="margin-left:auto;margin-right:4px;"
        elif label!=items[0][0]:
            style+=f"margin-left:{8 if w>=232 else 4}px;"
        if label=="More" and (state in ["More","NarrowKey","BusyMenu","NarrowMenu","DataMenu","HomeMenu","MinMenu","W199Menu","EmptyMenu","HiddenEmptyMenu"]) or label=="Back" and s=="Keys":
            style+=f"background:{PRESS};"
        if label=="Back" and s=="Tip":
            style+=f"background:{TILES[0]};"
            target="History"
        if label=="Toggle Sidebar" and s=="Focus":
            style+="outline:3px solid var(--ring);"
        disabled = label in ["Back","Forward"] and not target or not host and label in ["Back","Forward","Reload"]
        buttons += control(label,None if disabled else target,icon(label),style+("opacity:.35" if disabled else ""),reason="Unavailable" if disabled else "Sidebar visibility belongs to B")
    bar = box(buttons,"height:46px;align-items:center;padding-top:1px",name="Navigation")
    field = control("Edit URL",None,text(host or "Search or enter URL"),"flex:1;min-width:0;align-items:center",reason="Command bar in D")
    if host:
        for label in ["Copy Link","Site controls"]:
            field+=control(label,None,icon(label),center+"width:24px;height:24px;border-radius:6px",reason="Page actions in C")
    return bar+box(field,f"margin:0 8px 8px;padding:0 4px 0 8px;align-items:center;height:36px;gap:4px;font-size:13px;background:var(--field);border-radius:{R}px",name="URL field")

def favorites(s,w):
    if s in ["NewHover","NewFocus","NewPress","Empty","HiddenEmpty","NoPins","HiddenToday","Other","Single","Cleared","Today","ClearHover","ClearPress","Restored","ClearFocus","HiddenPins","Hidden"]:
        return ""
    count = {"One":1,"Three":3,"Eight":8,"Wide":8,"Home":8,"Min":8,"W178":8,"W199":8,"W200":8,"W231":8,"W232":8,"Max":8}.get(s,4)
    cols = favorite_columns(w)
    lines = ""
    if s=="Extensions":
        items = "".join(control("Extension "+name,None,icon(name),center+"flex:1;height:32px;background:var(--field);border-radius:8px",reason="Extension actions in C") for name in ["Wave","Sun","Book","Leaf"])
        lines += box(items,"gap:8px",name="Extensions")
    for start in range(0,count,cols):
        line = ""
        for i in range(start,min(count,start+cols)):
            name = ["Atlas","Tides","Herbs","Journal","Solstice","Ridges","Sound","Flora"][i]
            symbol = box(badge(i),center+"width:20px;height:20px",name="Favicon") if i!=2 else box("H",center+"font-size:11px;font-weight:600;background:var(--press);width:20px;height:20px;border-radius:5px")
            if i==0 and s=="TileRename":
                symbol = box("Atlas","background:#bedbff;color:#162736")
            if i==0 and s in ["Tiles","TileHover","TilePress","TileFocus"]:
                symbol+=box("","position:absolute;top:6.5px;right:7.5px;width:10px;height:10px;border:1.5px solid var(--panel);border-radius:50%;background:var(--ink)",name="Unread")
            if i in [1,3] and s in ["Tiles","TileRead","TileLoading","TileHover","TilePress","TileFocus","TileRename"]:
                symbol+=box(icon("Audio" if i==1 else "Muted",12),"position:absolute;bottom:4px;right:5px",name="Playback")
            style = center+f"flex:1;min-width:0;height:{TILE}px;border-radius:{R}px;background:var(--tile);position:relative;"
            if i==0 and s=="TileFocus":
                style+="outline:3px solid var(--ring);"
            target = {"TileHover":"TilePress","TileRename":"Tiles","TileRead":None}.get(s,"TileLoading") if i==0 else None
            if i==0 and s=="One":
                symbol=box(symbol,f"opacity:{metric('unloadedOpacity')}")
            line+=control(name,target,symbol,style,reason="Other favourite destinations repeat the same flow",cls="tile")
        line+=box("","flex:1")*max(0,start+cols-count)
        lines+=box(line,f"gap:{GAP}px","favorites","Tile row")
    return box(lines,column+f"gap:{GAP}px;margin:0 {GAP}px 22px",name="Favourites")

def space(s):
    collapsed = s in ["Collapsed","Kept","CollapsedHover"]
    hover = s in ["SpaceHover","SpacePress","CollapsedHover","SingleSpace"]
    name = {"Long":"Northern coast and estuary field surveys","SpaceRename":"Wetlands","Renamed":"Wetlands","Other":"Garden","Icon":"✳ Coast","Empty":"Garden","HiddenEmpty":"Garden"}.get(s,"Coast")
    prefix = box(icon("Forward" if collapsed else "Down",CHEVRON),"width:24px",name="Disclosure") if hover or collapsed else ""
    target = "Space" if collapsed else "Kept" if s in ["Away","Hint","PinHover"] else "Collapsed"
    if s=="SpaceRename":
        target="Renamed"
    label = text(name,"background:#c4deff;color:#172536" if s=="SpaceRename" else "")
    body = control("Save name" if s=="SpaceRename" else "Toggle pins",target,prefix+label,f"align-items:center;flex:1;min-width:0;height:{CHEVRON}px")
    if hover:
        body+=control("Space menu","SingleMenu" if s=="SingleSpace" else "SpaceMenu",icon("More"),center+"height:24px;width:24px;"+("background:var(--press);border-radius:4px" if state=="SpaceMenu" else ""))
    return box(body,f"height:{metric('spaceRowHeight')}px;margin:0 8px;padding:0 16px 0 8px;align-items:center;font-weight:500;transform:translateY(-2px);padding-bottom:15px",name="Space name")

def row(label, target, symbol, *, selected=False, fill="", depth=0, detail="", faded=False, extra="", edit=False):
    bg = "var(--selected)" if selected else f"var(--{fill})" if fill else "transparent"
    shadow = "var(--shadow)" if selected else "none"
    title = text(label,("font-size:13px;" if detail else "")+("background:#c4deff;color:#182834;" if edit else ""))
    if detail:
        title+=text(detail, "font-size:10px" if detail.startswith("Double") else "font-size:11px")
    style = f"height:{FILL}px;align-items:center;flex:1;min-width:0;padding-left:{metric('rowIconInset')}px;gap:10px;"
    left = box(symbol,f"opacity:{metric('unloadedOpacity') if faded else 1}",name="Status icon")+box(title,column+"min-width:0;flex:1;gap:2px;"+("color:var(--quiet)" if faded else ""),name="Title and detail")
    body = control(label,target,left,style,reason="No additional page drawn")+extra
    return box(box(body,f"height:{FILL}px;width:100%;align-items:center;padding-right:8px;background:{bg};border-radius:{R}px;box-shadow:{shadow}",name="Row fill"),f"margin:0 8px 0 {8+16*depth}px;height:{PITCH}px;align-items:center",name=label+" row")

def split(s):
    triple = s in ["Triple","Middle","Third"]
    labels = ["Bay","Reef","Port"] if triple else ["Bay","Reef"]
    cells = ""
    for i,label in enumerate(labels):
        active = i=={"Right":1,"Third":2,"Middle":1}.get(s,0) and s!="Globe"
        radius = metric("splitSegmentRadius")
        left,right = (R if i==0 else radius),(R if i==len(labels)-1 else radius)
        style = f"flex:1;min-width:0;height:{FILL}px;align-items:center;padding:0 6px 0 10px;gap:6px;font-size:{metric('splitSegmentTitleSize')}px;border-radius:{left}px {right}px {right}px {left}px;"
        style+="background:var(--selected);box-shadow:var(--shadow)" if active else "background:var(--over)"
        mark = icon("Globe") if s=="Globe" and i else badge(i)
        if active and state in loading_base:
            mark=icon("Loading")
        if s=="Globe":
            mark=box(mark,f"opacity:{metric('unloadedOpacity')}")
        dest = (["Triple","Middle","Third"] if triple else ["Split","Right"])[i]
        cells+=control("Focus "+label,None if active else dest,mark+text(label),style,reason="Focused pane")
    return box(cells,f"height:{PITCH}px;align-items:center;margin:0 8px;gap:{metric('splitSegmentGap')}px",name="Split row")

def pins(s):
    if s in ["Collapsed","CollapsedHover","Empty","Other","HiddenEmpty","NoPins","HiddenToday"]:
        return ""
    off = s in ["OffHover","Unloaded"]
    extra = ""
    if s in ["PinHover","OffHover"]:
        extra=control("Archive Tab" if off else "Close Tab","Removed" if off else "Unloaded",icon("Stop" if off else "Close"),center+"width:28px;height:28px;border-radius:4px")
    detail = {"Hint":"Double-click to rename","Away":"delta.test"}.get(s,"")
    content = "" if s=="Removed" else row("Field log","PinRename" if s=="Hint" else "PinHover",badge(3),selected=s in ["Kept","Away","Hint","PinRename","PinHover"],fill="over" if extra else "",detail=detail,faded=off,extra=extra,edit=s=="PinRename")
    if s=="Kept":
        return content
    opened = s in ["Nested","Child","EmptyFolder"]
    folderTarget = {"Folder":"FolderPress","FolderHover":"FolderPress","Child":"Retained","Retained":"Child","Nested":"Folder","FolderRename":"Folder","EmptyFolder":"Folder"}.get(s,"Nested")
    content+=row("Surveys",folderTarget,icon("Open" if opened else "Folder"),fill={"FolderHover":"over","FolderPress":"press"}.get(s,""),edit=s=="FolderRename")
    if s=="EmptyFolder":
        content+=box("No tabs",f"height:{metric('noTabsRowHeight')}px;font-size:{metric('secondaryFontSize')}px;padding-left:34px;align-items:center;color:var(--quiet)")
    if s in ["Nested","Child","Retained"]:
        content+=row("Winter",None,icon("Open"),depth=1)+row("Transects",None,icon("Open"),depth=2)
        content+=row("Dune map","Child" if s=="Nested" else None,badge(2),depth=3,selected=s in ["Child","Retained"],fill="over")
    if s=="NewFolder":
        content+=row("Untitled",None,icon("Folder"),edit=True)
    return content

def today(s):
    empty = s in ["Cleared","Empty","HiddenEmpty","HiddenPins","Other","Kept"]
    hidden = s in ["Hidden","HiddenEmpty","HiddenPins","HiddenToday"]
    body=""
    if not empty:
        line=box("","height:1px;flex:1;background:currentColor;opacity:.24;margin-right:16px")
        shade={"ClearHover":"var(--over)","ClearPress":"var(--press)"}.get(s,"transparent")
        clear = control("Clear Today","ClearPress", "Clear",center+f"height:24px;width:48px;font-size:11px;font-weight:500;background:{shade};border-radius:6px;"+("outline:3px solid var(--ring)" if s=="ClearFocus" else ""))
        body+=box(line+clear,f"margin:0 16px 0 18px;height:{metric('todayDividerHeight')}px;align-items:center;color:var(--quiet)",name="Today divider")
    if not hidden:
        shade = {"NewHover":"var(--over)","NewPress":"var(--press)"}.get(s,"transparent")
        body+=control("New Tab","NewPress" if s!="NewPress" else None,icon("Add")+text("New Tab"),f"height:{FILL}px;gap:10px;align-items:center;margin:2.5px 8px;padding-left:10px;color:var(--quiet);background:{shade};border-radius:{R}px;"+("outline:3px solid var(--ring)" if s=="NewFocus" else ""),reason="Opens command bar in D")
    if empty:
        return body
    if s in ["Split","Right","Triple","Third","Middle","Globe","SplitDark"]:
        return body+split(s)
    if s in ["Audio","Muted","Media","Paused","Quiet","Source"]:
        muted=s in ["Muted","Quiet"]
        speaker=control("Unmute" if muted else "Mute","Audio" if muted else "Muted",icon("Muted" if muted else "Audio"),center+"width:24px;height:24px")
        body+=row("Ocean radio",None,badge(1),extra=speaker,selected=s in ["Audio","Muted","Source"])
    if s in ["Today","ClearPress","ClearHover","ClearFocus","Restored","NewHover","NewFocus","NewPress"]:
        return body+row("Tide times","Selected",badge(1),faded=s=="Restored")+row("Bay map","Read",badge(0),faded=s=="Restored")
    extra=""
    if s in ["Hover","Pressed","Selected","CloseKey"]:
        extra=control("Archive Tab","Archived",icon("Stop"),center+"width:28px;height:28px;border-radius:4px;"+("background:var(--press)" if s=="CloseKey" else ""))
    if s!="Archived":
        symbol=icon("Warning") if s=="Crashed" else icon("Loading") if s in ["Loading","Retry"] or state in ["HomeLoading","MinLoading","W199Loading"] else badge(1)
        body+=row("Tide times",{"Hover":"Pressed","Crashed":None,"Rows":"Hover"}.get(s,"Selected"),symbol,selected=s not in ["Hover","Rows","Pressed","Audio","Muted","Source","Child","Retained","PinHover","Away","Hint","PinRename","TileRead","TileLoading","Read","History"],fill={"Hover":"over","Pressed":"press"}.get(s,""),extra=extra,faded=s=="Crashed")
    unread=s in ["Rows","Hover","Pressed","Selected","CloseKey","Home","Wide","Dark","Min","W178","Max","W199","W200","W231","W232","PinHover","Unloaded","Removed","OffHover","PinRename"]
    dot = box("",f"width:{metric('unreadDotSize')}px;height:{metric('unreadDotSize')}px;margin-right:8px;background:var(--ink);border-radius:50%",name="Unread") if unread else ""
    body+=row("Bay map","Read",badge(0),selected=s in ["Read","History","Archived"],extra=dot)
    if s in ["Rows","Hover","Pressed","Wide","Dark","Home","Min","W178","Selected","CloseKey","Archived","Read","Max","W199","W200","W231","W232","PinHover","Unloaded","Removed","OffHover","PinRename","Hint"]:
        body+=row("Water survey","Split",badge(2),selected=s in ["Rows","Hover","Pressed"])
    return body

def dock(s,w):
    count = 12 if s in ["Dense","DenseDark"] else 1 if s in ["Single","SingleSpace"] else 5 if s in ["Dock","DockPress","DockHover","DockFocus","Other","Library","NewFolder"] else 3
    active = 1 if s in ["Other","Empty","HiddenEmpty"] else 0
    left = control("Library","Library",icon("Library"),center+"width:32px;height:32px;border-radius:8px;"+("background:#2f6f73;color:white" if s=="Library" else "border:2px solid #2f6f73;border-right-color:transparent;border-radius:50%" if s=="Progress" else ""))
    cells=""
    share=min(34,((w-83)*2//count)/2)
    for i,letter in enumerate("CGNRTFWAPVKL"[:count]):
        dense=share<22 and i!=active
        size=((w-105)*2//(count-1))/2 if dense else max(22,share)
        style=center+f"width:{size}px;height:24px;border-radius:6px;font-size:15px;"
        if i==active:
            style+="background:var(--field);font-weight:700;"
        if i==1:
            style+={"DockHover":"background:rgba(0,0,0,.045)","DockFocus":"outline:3px solid var(--ring)","DockPress":"background:rgba(0,0,0,.078)"}.get(s,"")
        glyph = box("","width:5px;height:5px;background:currentColor;opacity:.55;border-radius:50%") if dense else "✳" if s=="Icon" and i==0 else "W" if s=="Renamed" and i==0 else letter
        target="Dock" if i==0 and active else "DockPress" if i==1 and not active else None
        cells+=control("Space "+letter,target,glyph,style,reason="Current space" if i==active else "Same switch with another destination")
    plus=control("Add","Plus",icon("Add"),center+"width:32px;height:32px;border-radius:8px;"+("background:var(--press)" if state=="Plus" else ""))
    return box(left+box(cells,center+"flex:1",name="Space cells")+plus,"padding:0 10px 9px 9px;align-items:center;"+("" if s in ["Media","Paused","Quiet"] else "margin-top:auto;"),name="Dock")

def media(s):
    top=control("Show source tab","Source",text("Ocean radio"),"align-items:center;flex:1;font-size:12px;font-weight:500")
    top+=control("Picture in Picture",None,"▣",center+"width:22px",reason="Separate window")
    top+=control("Hide media player","Rows",icon("Stop",12),center+"width:22px")
    items = [("Previous track",None,"◀|"),("Play" if s=="Paused" else "Pause","Media" if s=="Paused" else "Paused","▶" if s=="Paused" else "Ⅱ"),("Next track",None,"|▶"),("Unmute tab" if s=="Quiet" else "Mute tab","Media" if s=="Quiet" else "Quiet",icon("Muted" if s=="Quiet" else "Audio"))]
    bottom = box(badge(1),center+"flex:1")+"".join(control(label,t,mark,center+"flex:1",reason="Track metadata outside A") for label,t,mark in items)
    return box(box(top,"height:24px;gap:2px",name="Source")+box(bottom,"height:24px;gap:2px",name="Playback"),column+"margin:auto 8px 6px;padding:3px 6px;gap:2px;height:56px;background:white;border-radius:8px",name="Media card")

def overlay(s,w, sample=False):
    items = {
        "Plus":["New Space","New Folder"],
        "SpaceMenu":["Rename Space…","Edit Look…","Space Settings…","","New Folder","","Delete Space…"],
        "FolderMenu":["New Nested Folder…","Rename…","Duplicate","Move to","Delete"],
        "TileMenu":["Copy Link","Rename…","Move to","Close Tab","Remove Favorite"],
        "PinMenu":["Copy Link","Rename…","Duplicate","Add Split View","Edit Pinned Page","Move to","Close Tab","Remove Pin"],
        "RowMenu":["Copy Link","Share","Rename…","Duplicate","Add Split View","Move to","Archive Tab","Archive Tabs Below"],
    }
    items["SingleMenu"]=items["Context"]=items["SpaceMenu"]
    commands=["Reload","Force Reload","Find in Page…","","Clear Cache","Clear Cookies","","Toggle Sidebar","","Zoom In","Zoom Out","","Print…","Settings…"]
    keys=dict(zip(commands,["⌘R","⇧⌘R","⌘F","","","","","⌘S","","⌘+","⌘−","","⌘P","⌘,"]))
    reload=reloads.get(menus[s],"Loading" if s in ["More","BusyMenu"] else None)
    targets={"Reload":reload,"Force Reload":reload,"New Folder":"NewFolder","New Nested Folder…":"NewFolder","Rename Space…":"SpaceRename",
             "Rename…":{"TileMenu":"TileRename","FolderMenu":"FolderRename","PinMenu":"PinRename"}.get(s),"Archive Tab":"Archived",
             "Close Tab":"Unloaded" if s=="PinMenu" else None}
    if s in ["Context","SingleMenu","SpaceMenu","FolderMenu"]:
        targets.pop("New Folder",None)
        targets.pop("New Nested Folder…",None)
    if s in ["Context","SingleMenu"]:
        targets.pop("Rename Space…",None)
    content=""
    for label in items.get(s,commands):
        if not label:
            content+=box("","height:1px;background:#0002;margin:4px 8px")
            continue
        disabled=(s=="DataMenu" and label in ["Clear Cache","Clear Cookies"]) or (s in ["EmptyMenu","HiddenEmptyMenu"] and label not in ["Settings…","Toggle Sidebar"]) or (s=="SingleMenu" and label=="Delete Space…")
        style=f"align-items:center;gap:16px;padding:0 9px;border-radius:{OPTION_RADIUS}px;height:24px;"+("color:#676970;" if disabled else "")
        key=keys.get(label,"›" if label=="Move to" else "")
        reason={"Add Split View":"Split this tab and focus a new pane with New Tab", "New Nested Folder…":"Start renaming Untitled inside Surveys, one level deeper"}.get(label,"Destination outside this example")
        content+=control(label,None if disabled else targets.get(label),text(label)+(box(key,name="Shortcut") if key else ""),style,reason="Disabled in this context" if disabled else reason,cls="option")
    x,y={"Plus":(w-52,578),"SingleMenu":(w-50,180),"SpaceMenu":(w-50,180),"Context":(80,161),"FolderMenu":(110,232),"RowMenu":(120,302),"TileMenu":(44,116),"PinMenu":(90,198)}.get(s,(w-28,36))
    backdrop = "" if sample else control("Dismiss",menus[s],"","position:absolute;inset:0;background:#10182012",True)
    position = "" if sample else f"position:absolute;left:{x}px;top:{y}px;"
    return backdrop+box(content,column+position+f"width:208px;padding:{MENU_INSET}px;font-size:13px;color:#1d1d1f;background:#f6f7f8fa;border-radius:{MENU_RADIUS}px;box-shadow:0 8px 26px #0003,0 0 0 1px #0002",name=titles[s])

def review(s,group):
    ref=notes.get(state,notes.get(s,""))
    label="RECORDED" if ref.startswith("SQ-") else "OBSERVE"
    if state in ("One","Three"):
        label="ASSUMPTION"
    body=box("SIDEBAR   /   "+str(group+1).zfill(2),"color:#30676b","marker")
    body+=box(flows[group][0],"font-size:22px;letter-spacing:-.6px;font-weight:650;margin-top:10px")
    body+=box("750 pt window · left 522 pt","font-size:12px;color:#53636a;margin-top:8px")
    if ref:
        body+=box(label,"margin-top:24px;color:#53636a","marker")+box(ref,"margin-top:8px;font-size:14px;line-height:1.45")
    if not locked:
        hints=[label for label,link,*_ in links if link and label!="(by itself)"]
        body+=box("IN THIS EXAMPLE" if hints else "END OF EXAMPLE","margin-top:auto;color:#526269","marker")
        for label in hints:
            body+=box(escape(label),"margin-top:9px;font-size:13px;line-height:1.3;color:#23575b")
        body+=box("Use Play on the map to open another example.","margin-top:20px;border-top:1px solid #cbd6d8;padding-top:14px;font-size:12px;line-height:1.45;color:#526269")
    return box(body,column+"padding:24px 18px;width:226px;background:#f6f8f8;color:#19292e;border-left:1px solid #ccd6d6")

def page_sample(host,s):
    if not host or s in ["Library","Crashed","Data"]:
        return box("Page outside A","padding:48px 24px;height:100%;opacity:.8")
    title={"tide.test":"High water","water.test":"Water survey","bay.test":"North bay","reef.test":"Outer reef","port.test":"Port calls","log.test":"Field log","radio.test":"Ocean radio","delta.test":"Estuary","dune.test":"Dune trail","atlas.test":"Coast atlas"}[host]
    contours="".join(f'<path d="M-20 {150+i*9} Q90 {50+i*8} 180 {108+i*7} T500 {35+i*9}" fill="none" stroke="currentColor" stroke-width="1"/>' for i in range(16))
    chart=f'<svg width="480" height="300" style="opacity:.28" aria-hidden="true">{contours}</svg>'
    content=box("SAMPLE PAGE   /   NORTH COAST","font-size:10px;letter-spacing:1.6px;font-weight:600")
    content+=box(title,"margin-top:24px;font:34px Georgia,serif")
    if host=="tide.test":
        content+=box("South pier · 07:42 · 3.8 m","margin-top:12px;font-size:13px")
    return box(content,column+"padding:52px 24px 0;opacity:.78;white-space:nowrap")+chart

LIGHT = "#d6dde0"
LABEL = ("#1d1d1f", "#ebebeb")
QUIET = ("#435158", "#c3beca")
FIELD = ("rgba(255,255,255,0.55)", "rgba(255,255,255,0.1)")
TILES = ("rgba(0,0,0,0.08)", "rgba(255,255,255,0.08)")
PRESS = "rgba(0,0,0,0.18)"

def appearance(s):
    dark=s in ["Dark","DenseDark","SplitDark"]
    rgb="255,255,255" if dark else "0,0,0"
    theme="Dark" if dark else "Light"
    bg=DARK if dark else LIGHT
    selected=f"rgba(255,255,255,{metric('rowSelectedFillAlphaDark')})" if dark else "#fff"
    shadow="none" if dark else "0 1px 2px rgba(0,0,0,.08)"
    return f"--panel:{bg};background:{bg};color:{LABEL[dark]};--quiet:{QUIET[dark]};--ink:{TEAL};--field:{FIELD[dark]};--tile:{TILES[dark]};--selected:{selected};--shadow:{shadow};--over:rgba({rgb},{metric('rowHoverFillAlpha'+theme)});--press:rgba({rgb},{metric('rowPressedFillAlpha'+theme)});--ring:#488dda;"

def address(s):
    host="tide.test"
    for url,ids in [("", "Empty HiddenEmpty Other HiddenPins Cleared Today NewHover NewPress NewFocus Restored ClearPress ClearHover ClearFocus Globe"),("bay.test","Split Triple Read History Archived SplitDark"),("reef.test","Right Middle"),("port.test","Third"),("log.test","PinHover Kept Hint PinRename"),("delta.test","Away"),("atlas.test","TileLoading TileRead"),("radio.test","Audio Muted Source"),("dune.test","Child Retained"),("water.test","Rows Hover Pressed"),("data:","Data")]:
        if s in ids.split():
            host=url
    return host

def feedback(state, sample=False):
    if state in ["Tip","Keys","PinHover","OffHover","CloseKey","Hover"]:
        x,y,label,keys={"Tip":(131,41,"Go Back","⌘ ["),"Keys":(131,41,"Go Back","⌘ ["),"PinHover":(212,219,"Close Tab","⌘ W"),"OffHover":(212,219,"Archive Tab",""),"CloseKey":(214,360,"Archive Tab","⌘ W"),"Hover":(214,360,"Archive Tab","")}[state]
        caps="".join(box(key,center+f"border:1px solid #fff6;border-radius:4px;height:19px;min-width:19px;background:{'#68747a' if state in ['Keys','CloseKey'] else '#ffffff15'}") for key in keys.split())
        position="" if sample else f"pointer-events:none;position:absolute;left:{x}px;top:{y}px;"
        return box(box(label,name="Action")+caps,position+"align-items:center;color:white;background:#25282c;gap:4px;padding:5px 10px;font-size:12px;border-radius:16px;box-shadow:0 3px 10px #0003",name="Shortcut hint")
    if state=="Cleared":
        position="" if sample else "position:absolute;left:282px;bottom:24px;"
        return box(box("Tabs cleared",name="Message")+control("Undo","Restored","Undo",center+"height:44px;width:56px;color:#abebed"),position+"align-items:center;gap:12px;padding:0 12px;border-radius:11px;background:#242a30;color:white",name="Undo toast")
    return ""

def render(state, group):
    global locked
    s=menus.get(state,loading_base.get(state,state))
    w=widths.get(s,240)
    dark=s in ["Dark","DenseDark","SplitDark"]
    style=appearance(s)
    host=address(s)
    locked=state in menus or state in auto
    content=header(s,w,host)+favorites(s,w)+space(s)+pins(s)+today(s)
    if s in ["Media","Paused","Quiet"]:
        content+=media(s)
    content+=dock(s,w)
    rail=box(content,column+f"width:{w}px;height:688px;","rail","Sidebar")
    page=box(page_sample(host,s),column+f"width:{740-w}px;margin:10px 10px 10px 0;overflow:hidden;border-radius:11px;background:{'#232327' if dark else '#fff'};box-shadow:0 1px 5px #0001")
    window=box(rail+page,style+"width:522px;overflow:hidden")
    if state in resize:
        pos=resize.index(state)
        for n,direction in [(-1,"narrower"),(1,"wider")]:
            if 0<=pos+n<len(resize):
                target=resize[pos+n]
                allowed.setdefault(state,set()).add(target)
                label=f"Drag edge {direction} · {widths.get(target,240)} pt"
                window+=control(label,target,"",f"position:absolute;left:{w-22}px;top:{390 if n<0 else 100}px;width:44px;height:190px;cursor:col-resize")
    root=window+review(s,group)
    locked=False
    if state in menus:
        root+=overlay(state,w)
    if state=="Loading":
        root+=control("(by itself)","Loaded","","position:absolute;inset:0;z-index:0")
    if state in auto:
        root+=control("(by itself)",auto[state],"","position:absolute;inset:0")
    root+=feedback(state)
    if state=="Cleared":
        links.append(("(by itself)",None,"Toast expires after five seconds in D"))
    return box(root,"height:100%;position:relative","proto")

notes.update(Unloaded="Close Tab keeps the pin and returns to Tide times, the last page in use.",
             Removed="The pin is archived. Tide times stays selected.",
             Media="SQ-13 · A hidden tab is playing. Select its heading to return.",
             Today="SQ-14 · No shortcut is assigned to Clear.", Folder="SQ-15 · Release toggles the folder without animation. Compare the two states.",
             TileMenu="SQ-16 · Close Tab keeps the favourite. Remove Favorite deletes it.", TileRename="SQ-16 · Rename on the tile.",
             Dark="Same layout in dark appearance.", NarrowMenu="Reload and Toggle Sidebar remain available.",
             BusyMenu="Dismiss to return to the loading page.", RowMenu="Right-click a Today tab.",
             TileHover="SQ-5 · Hover keeps the 8% fill.", TilePress="SQ-5 · Press keeps the 8% fill.")
for group,(name,grid) in enumerate(flows):
    ids=[i for line in grid for i in line]
    for state in ids:
        links=[]
        root=render(state,group)
        m.screen(state,f"{titles[state]} · {widths.get(menus.get(state,state),240)} pt",root,links)

entries=set("Home Header NarrowKey Data Tiles TileFocus One Three Eight Rows Audio Media Crashed Away Hint Split Triple SplitDark Globe Folder EmptyFolder Today ClearFocus NoPins Empty HiddenEmpty Hidden HiddenPins HiddenToday Dock Dense DenseDark Single Progress Space Long Icon Kept SingleSpace Extensions Dark".split())
seen=set(entries)
for _ in m.screens:
    seen.update(t[1][1:] for k in list(seen) for t in m.screens[k][2] if t[1])
assert seen==set(m.screens),set(m.screens)-seen
for menu,source in menus.items():
    assert {k for k,(_,_,items) in m.screens.items() if any(t[1]=="#"+menu for t in items)}=={source},menu

m.set_tokens(
    intro="Ararat AppKit values in points. SidebarMetrics and mock-values.json supply the mapped values. SQ-3 sets the grid and SQ-11 keeps the 16 pt disclosure. Label colours approximate the system appearance.",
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

def sheet(title, intro, states, draw, height):
    global state
    cells=""
    for state in states.split():
        s=menus.get(state,loading_base.get(state,state))
        w=widths.get(s,240)
        part=draw(s,w)
        caption=titles[state]+f" · {w} pt"
        sample=box(part,column+appearance(s)+f"width:{w}px;justify-content:center;min-height:64px;padding:10px 0","proto",title)
        cells+=box(box(caption,"font-size:13px;font-weight:500")+sample,column+"gap:8px")
    heading=box(title,"font-size:24px;font-weight:650")+box(intro,"max-width:76ch;font-size:15px;line-height:1.45")
    root=box(heading+box(cells,"flex-wrap:wrap;align-items:start;gap:24px"),column+f"gap:16px;padding:16px;width:{m.pw}px;box-sizing:border-box;font-family:{FONT};color:#182a2e")
    m.sheet("Parts-"+title.replace(" ","-"),title,root,height)

locked=True
sheet("Header","Buttons stay 24 pt square. More remains at the trailing edge as the host stretches. Reload appears at 200 pt and Toggle Sidebar at 232 pt.",
      "Min Home W199 W200 W231 W232 Header Max Tip Keys Focus NarrowKey More Loading Stopped History Empty Data Dark",
      lambda s,w: header(s,w,address(s)),1250)
sheet("Favourites","Each row reserves two slots below 228 pt and four above or at it. Empty slots keep their width. With no tiles the space name follows the field after 8 pt.",
      "One Three Home W178 W231 Eight Tiles TileHover TilePress TileFocus TileLoading TileRead TileRename Dark Extensions Empty",
      lambda s,w: favorites(s,w) or header(s,w,address(s))+space(s),1400)
sheet("Space name","The disclosure keeps its 16 pt icon. The title yields to the menu and truncates at the trailing edge.",
      "Space SpaceHover SpacePress SpaceMenu Collapsed CollapsedHover Icon Long SpaceRename Renamed Kept",
      lambda s,w: space(s),650)
sheet("Pins and folders","Each level adds 16 pt. A collapsed parent retains the path to the active pin. Close unloads the pin before Archive removes it.",
      "PinHover Unloaded OffHover Removed Hint PinRename Away Kept Folder FolderHover FolderPress Nested Child Retained EmptyFolder FolderRename NewFolder",
      lambda s,w: pins(s),1300)
sheet("Tab rows","A 36 pt fill sits inside a 41 pt pitch. Loading and crash replace the icon. The trailing action changes with the row state.",
      "Rows Hover Pressed Selected CloseKey Archived Read Loading Crashed Retry Audio Muted Dark",
      lambda s,w: today(s),1300)
sheet("Split panes","Divide the available width equally with 2 pt gaps. Inner ends use 4 pt corners and outside ends follow the row.",
      "Split Right BayLoading ReefLoading Triple Middle Third SplitDark Globe",
      lambda s,w: split(s),600)
sheet("Today","Clear disappears with the last entry. Hiding New Tab also removes its pitch. The space name anchors the empty examples.",
      "Today ClearHover ClearPress ClearFocus Restored NoPins NewHover NewPress NewFocus Empty Hidden HiddenEmpty HiddenPins HiddenToday",
      lambda s,w: space(s)+pins(s)+today(s),1750)
sheet("Media","Two fixed rows sit above the dock. The heading fills the space left by picture in picture and hide.",
      "Media Paused Quiet",lambda s,w: media(s),350)
sheet("Dock","Fixed 32 pt end buttons flank the 24 pt selection. Below 22 pt per space the active glyph keeps 22 pt and the other cells share the rest.",
      "Single Home Dock DockHover DockPress DockFocus Other Dense DenseDark Icon Library Progress Plus",
      lambda s,w: dock(s,w),650)
sheet("Menus","Rows fill a 208 pt menu. Shortcuts align at the trailing edge. A disabled command keeps its place.",
      "More BusyMenu DataMenu EmptyMenu Plus SpaceMenu SingleMenu Context FolderMenu PinMenu RowMenu TileMenu",
      lambda s,w: overlay(state,w,True),1300)
sheet("Feedback","Shortcut hints hug their contents. Only the current row shows the close shortcut. Undo stays available for five seconds.",
      "Tip Keys PinHover OffHover Hover CloseKey Cleared",lambda s,w: box(feedback(state,True),center),450)

m.build(flows, __file__)
