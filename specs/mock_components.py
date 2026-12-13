import re
from html import escape

from mock_tokens import (
    FONT, SETTINGS_METRICS, SETTINGS_PANES, SETTINGS_THEMES,
    TOAST_HEIGHT, LINK_SIZE, TOAST_RADIUS, TOAST_FILL,
    DARK, FIELD, FILL, HEADER_RADIUS, LABEL, LIGHT, PAGE_BUTTON, PITCH, PRESS, QUIET, R, RING,
    TEAL, TILE, TILES, metric,
)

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

def appearance(dark):
    rgb="255,255,255" if dark else "0,0,0"
    theme="Dark" if dark else "Light"
    bg=DARK if dark else LIGHT
    selected=f"rgba(255,255,255,{metric('rowSelectedFillAlphaDark')})" if dark else "#fff"
    shadow="none" if dark else "0 1px 2px rgba(0,0,0,.08)"
    return f"--panel:{bg};background:{bg};color:{LABEL[dark]};--quiet:{QUIET[dark]};--ink:{TEAL};--field:{FIELD[dark]};--tile:{TILES[dark]};--selected:{selected};--shadow:{shadow};--over:rgba({rgb},{metric('rowHoverFillAlpha'+theme)});--press:rgba({rgb},{metric('rowPressedFillAlpha'+theme)});--ring:{RING};"

def row_close(control, label, target, *, pinned=False, style=""):
    return control(label,target,icon("Close" if pinned else "Stop"),
                   center+"width:28px;height:28px;border-radius:4px"+style)

def row(control, label, target, symbol, *, selected=False, fill="", depth=0, detail="", faded=False, extra="", edit=False):
    bg = "var(--selected)" if selected else f"var(--{fill})" if fill else "transparent"
    shadow = "var(--shadow)" if selected else "none"
    title = text(label,("font-size:13px;" if detail else "")+("background:#c4deff;color:#182834;" if edit else ""))
    if detail:
        title+=text(detail, "font-size:10px" if detail.startswith("Double") else "font-size:11px")
    style = f"height:{FILL}px;align-items:center;flex:1;min-width:0;padding-left:{metric('rowIconInset')}px;gap:10px;"
    left = box(symbol,f"opacity:{metric('unloadedOpacity') if faded else 1}",name="Status icon")+box(title,column+"min-width:0;flex:1;gap:2px;"+("color:var(--quiet)" if faded else ""),name="Title and detail")
    body = control(label,target,left,style,reason="No additional page drawn")+extra
    return box(box(body,f"height:{FILL}px;width:100%;align-items:center;padding-right:8px;background:{bg};border-radius:{R}px;box-shadow:{shadow}",name="Row fill"),f"margin:0 8px 0 {8+16*depth}px;height:{PITCH}px;align-items:center",name=label+" row")

def header_button(control, label, target, *, gap=0, raised=False, pressed=False,
                  hovered=False, focused=False, disabled=False, reason):
    style = center+f"width:24px;height:24px;border-radius:{HEADER_RADIUS}px;margin-top:1px;"
    if raised:
        style+="z-index:2;"
    if label=="More":
        style+="margin-left:auto;margin-right:4px;"
    elif gap:
        style+=f"margin-left:{gap}px;"
    if pressed:
        style+=f"background:{PRESS};"
    if hovered:
        style+=f"background:{TILES[0]};"
    if focused:
        style+="outline:3px solid var(--ring);"
    if disabled:
        style+="opacity:.35"
    return control(label, None if disabled else target, icon(label), style, reason=reason)

def tile(control, name, target, glyph, *, initial=False, edit=False, unread=False,
         playback=None, focused=False, faded=False, reason):
    if edit:
        symbol = box(escape(name),"background:#bedbff;color:#162736")
    elif initial:
        symbol = box(escape(glyph),center+"font-size:11px;font-weight:600;background:var(--press);width:20px;height:20px;border-radius:5px")
    else:
        symbol = box(glyph,center+"width:20px;height:20px",name="Favicon")
    if unread:
        symbol+=box("","position:absolute;top:6.5px;right:7.5px;width:10px;height:10px;border:1.5px solid var(--panel);border-radius:50%;background:var(--ink)",name="Unread")
    if playback:
        symbol+=box(icon(playback,12),"position:absolute;bottom:4px;right:5px",name="Playback")
    style = center+f"flex:1;min-width:0;height:{TILE}px;border-radius:{R}px;background:var(--tile);position:relative;"
    if focused:
        style+="outline:3px solid var(--ring);"
    if faded:
        symbol=box(symbol,f"opacity:{metric('unloadedOpacity')}")
    return control(name,target,symbol,style,reason=reason,cls="tile")

def window_lights(control=None, *, inactive=False, fullscreen=None):
    colors=["#aaa"]*3 if inactive else ["#fe6058","#ffbe30","#29c842"]
    items=""
    for label,color in zip(("Close window","Minimize","Enter fullscreen"),colors):
        style=f"background:{color};width:14px;height:14px;border-radius:50%;border:1px solid #0001"
        if control:
            items+=control(label,fullscreen if label=="Enter fullscreen" else None,"",style+";z-index:3")
        else:
            items+=box("",style)
    return box(items,"gap:9px;width:80px;padding-left:12.5px"+(";align-items:center;height:46px" if control else ""),name="Window controls")

def page_button(control, name, target, *, reason, style="", symbol="", indicator="", suffix=""):
    shape=center+f"width:{PAGE_BUTTON}px;height:{PAGE_BUTTON}px;border-radius:6px"
    return control(name+suffix,target,(symbol or icon(name))+indicator,shape+style,reason=reason)

def navigation(control, buttons, host):
    field = control("Edit URL",None,text(host or "Search or enter URL"),"flex:1;min-width:0;align-items:center",reason="Command bar in D")
    if host:
        for label in ["Copy Link","Site controls"]:
            field+=page_button(control,label,None,reason="Page actions in C")
    return navigation_fields(buttons,field)

def navigation_fields(buttons, field, style=""):
    bar = box(buttons,"height:46px;align-items:center;padding-top:1px",name="Navigation")
    return bar+box(field,f"margin:0 8px 8px;padding:0 4px 0 8px;align-items:center;height:36px;gap:4px;font-size:13px;background:var(--field);border-radius:{R}px"+style,name="URL field")

def split_row(control, segments, focus, *, unloaded=False, loading=False):
    cells = ""
    for i,(label,action,target) in enumerate(segments):
        active = i==focus and not unloaded
        radius = metric("splitSegmentRadius")
        left,right = (R if i==0 else radius),(R if i==len(segments)-1 else radius)
        style = f"flex:1;min-width:0;height:{FILL}px;align-items:center;padding:0 6px 0 10px;gap:6px;font-size:{metric('splitSegmentTitleSize')}px;border-radius:{left}px {right}px {right}px {left}px;"
        style+="background:var(--selected);box-shadow:var(--shadow)" if active else "background:var(--over)"
        mark = icon("Globe") if unloaded and i else badge(i)
        if active and loading:
            mark=icon("Loading")
        if unloaded:
            mark=box(mark,f"opacity:{metric('unloadedOpacity')}")
        cells+=control(action,target,mark+text(label),style,reason="Focused pane" if active else "Outside this example")
    return box(cells,f"height:{PITCH}px;align-items:center;margin:0 8px;gap:{metric('splitSegmentGap')}px",name="Split row")

def bottom_dock(control, width, spaces, active, *, library, add, library_style="", add_style="", back=False, layout="", indicator=""):
    button=metric("libraryButtonSize")
    square=center+f"width:{button:g}px;height:{button:g}px;border-radius:8px;"
    left=control(*library,indicator+icon("Library"),square+library_style,back=back)
    cells=""
    count=len(spaces)
    share=min(34,((width-83)*2//count)/2) if count else 0
    for i,(label,target,glyph,extra) in enumerate(spaces):
        dense=share<22 and i!=active
        size=((width-105)*2//(count-1))/2 if dense else max(22,share)
        style=center+f"width:{size}px;height:24px;border-radius:6px;font-size:15px;"
        if i==active:
            style+="background:var(--field);font-weight:700;"
        elif abs(i-active)<1:
            style+=f"background:color-mix(in srgb,var(--field) {(1-abs(i-active))*100:g}%,transparent);"
        if dense:
            glyph=box("","width:5px;height:5px;background:currentColor;opacity:.55;border-radius:50%")
        cells+=control(label,target,glyph,style+extra,reason="Current space" if i==active else "Same switch with another destination")
    plus=control(*add,icon("Add"),square+add_style)
    return box(left+box(cells,center+"flex:1",name="Space cells")+plus,"padding:0 10px 9px 9px;align-items:center;"+layout,name="Dock")

def toast(message, position="", undo=None, spoken="", little_radius=None):
    label=escape(message)
    if undo:
        button=undo(center+"margin-left:auto;height:28px;width:52px;border-radius:6px;font-weight:600;")
        label=f'<span role="status" aria-label="{escape(spoken or message)}. Undo available." style="display:flex;align-items:center;flex:1">{label}{button}</span>'
    elif message=="Link copied":
        label=f'<span role="status" aria-label="{label}" style="display:flex;align-items:center;gap:8px">{icon("Copy Link",LINK_SIZE)}{label}</span>'
    if little_radius is not None:
        return box(label,center+position+f"height:{TOAST_HEIGHT}px;background:#2b2b30;color:white;padding:0 12px;border-radius:{little_radius}px;font-size:13px;font-weight:500",name="Little Window toast")
    width="200px" if undo else "144px" if message=="Link copied" else "auto"
    return box(label,center+position+f"width:{width};height:{TOAST_HEIGHT}px;gap:8px;background:{TOAST_FILL};color:white;padding:0 14px;border-radius:{TOAST_RADIUS}px;font-size:13px;font-weight:500;z-index:5",name="Page toast")


def settings_variables(theme):
    return ";".join(f"--{key}:{value}" for key, value in theme.items())

SETTINGS_CSS = (
    ".e{" + settings_variables(SETTINGS_THEMES[0]) + "}.e.night{" + settings_variables(SETTINGS_THEMES[1]) + "}" +
    """
.e{width:760px;height:540px;display:flex;position:relative;overflow:hidden;
color:var(--foreground);background:var(--page);font:13px/16px FONT;text-align:left;letter-spacing:-.12px}
.e.sample{width:auto;height:auto;overflow:visible;flex-direction:column}
.e.sample .modal{position:static;transform:none}
.e *{box-sizing:border-box}
.e .rail{width:180px;padding:0 10px;background:var(--rail);box-shadow:inset -1px 0 var(--separator)}
.e .hot:not([data-kind]),.e .idle{display:inline-flex;align-items:center;justify-content:center;min-width:26px;min-height:26px;text-decoration:none;color:inherit;gap:7px;border-radius:6px;vertical-align:middle}
.e .hot:hover{box-shadow:inset 0 0 0 30px #80808025}.e .hot:focus-visible{outline:2px solid var(--accent)}
.e .rail .nav,.e .find,.e .choice{width:100%;justify-content:flex-start;padding:0 8px;height:paneHeightpx;border-radius:paneRadiuspx;white-space:nowrap}
.e .find{background:var(--search);border-radius:20px;height:32px;margin:8px 0;color:var(--sub)}
.e .nav+.nav{margin-top:2px}.e .nav+.nav.group{margin-top:16px}.e .selected{background:var(--selected)}.e .rail svg{width:16px;height:16px}
.e .detail{width:580px;padding:0 19px;position:relative}
.e .bar,.e .row,.e .actions{display:flex;align-items:center;gap:8px}
.e .bar{height:52px;gap:14px;font-weight:600}.e .pager{display:flex;border-radius:20px;background:var(--capsule);overflow:hidden}
.e .pager>*{width:38px;height:36px;font-size:21px;font-weight:400}.e .pager>*+*{border-left:1px solid var(--selected)}
.e .hero{display:flex;flex-direction:column;align-items:center;gap:8px;padding:18px 0 16px}
.e .hero.about{padding-bottom:8px}.e .about .title{font-size:aboutTitlepx;line-height:31px}
.e .hero svg,.e .letter{width:56px;height:56px;font-size:40px;line-height:56px;text-align:center}
.e .title{font-size:titleSizepx;line-height:26px;font-weight:700;letter-spacing:-.6px}
.e .sub{font-size:12px;color:var(--sub);display:block;line-height:16px}
.e .card{background:var(--card);border-radius:cardRadiuspx;padding:0 separatorInsetpx;margin-bottom:cardGappx}
.e .row{min-height:54px;padding:5px 2px}.e .row+.row{border-top:1px solid var(--separator)}
.e .label{flex:1}.e .heading{font-size:12px;font-weight:600;margin:14px groupHeadingInsetpx 6px}
.e .hit{background:var(--selected);border:hitInsetpx solid var(--card);border-radius:cardRadiuspx;padding:2px 6px;margin:0 calc(hitInsetpx - separatorInsetpx)}
.e .btn,.e .field,.e .key{background:var(--page);box-shadow:0 1px 3px #0002,0 0 0 .6px #80808042;padding:3px 10px}
.e .field{min-width:150px;justify-content:flex-start}.e .key{background:var(--keycap);font-weight:500}
.e .primary,.e .choice:hover{background:var(--accent);color:var(--ink)}
.e .danger,.e .error{color:var(--destructive)}.e .error{margin:6px 0}
.e .disabled{opacity:.45}.e .record{outline:3px solid var(--accent)}
.e .track{display:flex;width:32px;height:20px;padding:2px;background:#898989;border-radius:12px}
.e .track.on{background:var(--accent);justify-content:flex-end}.e .track i{width:16px;background:white;border-radius:50%;box-shadow:0 1px 3px #0003}
.e .actions{justify-content:flex-end;padding:6px 0}
.e .edge{position:absolute;right:0;bottom:10px;height:84px}.e .edge i{width:5px;height:60px;background:#90909080;border-radius:8px}
.e .veil{position:absolute;inset:0;background:#0003;border-radius:0}.e .modal{position:absolute;left:470px;top:260px;transform:translate(-50%,-50%);width:370px;padding:18px;background:var(--rail);box-shadow:0 15px 45px #0004,0 0 0 1px #8886;border-radius:14px}
.e .modal.menu{left:auto;right:28px;transform:none;width:226px;padding:5px;border-radius:9px}
.e .modal strong{display:block;font-size:15px;margin-bottom:10px}.e .modal .actions{margin-top:12px}
.e .busy{position:absolute;inset:0}.e .clear{background:var(--destructive);color:white}.e .tile{display:inline-flex;align-items:center;justify-content:center;border-radius:7px;width:24px;height:24px;background:var(--accent);color:var(--ink);font-weight:600}
.e .meter{height:6px;border-radius:4px;background:var(--search);margin:8px 0}.e .meter i{display:block;height:6px;border-radius:4px;background:var(--accent)}
.e .compact .row{min-height:44px}.e .bindings .row{min-height:39px}.e .pages{justify-content:space-between}.e .spacecards .card{margin-bottom:7px}.e .spacecards .row{min-height:46px}.e .page{width:100%;padding:24px;background:#dcecea}.e .paper{margin-top:22px;border-radius:12px;height:436px;background:#fff;padding:54px;color:#425457}
""".replace("FONT", FONT)
)
for name, value in SETTINGS_METRICS.items():
    SETTINGS_CSS = SETTINGS_CSS.replace(name + "px", f"{value}px")
SETTINGS_PATHS = {
    "General": "M9 3H15L16 6L19 5L22 10L20 12L22 15L19 20L16 19L15 22H9L8 19L5 20L2 15L4 12L2 9L5 5L8 6Z M16 12a4 4 0 1 1-8 0a4 4 0 1 1 8 0",
    "Appearance": "M13 22C0 23 -2 4 11 2C23 1 26 16 17 15Q11 14 14 19Q16 22 13 22Z M6 10h1M10 6h1M15 7h1M18 11h1",
    "Websites": "M22 12a10 10 0 1 1-20 0a10 10 0 1 1 20 0 M2 12H22M12 2Q3 12 12 22Q21 12 12 2Z",
    "Tabs": "M7 7V3H21V17H17M3 7H17V21H3Z",
    "Shortcuts": "M2 5H22V19H2Z M5 9h1m3 0h1m3 0h1m3 0h1M5 12h1m3 0h1m3 0h1m3 0h1M8 15h8",
    "Air": "M2 10L22 2L15 22L11 13Z M11 13L22 2",
    "Spaces": "M3 3h7v7H3ZM14 3h7v7h-7ZM3 14h7v7H3ZM14 14h7v7h-7Z",
    "Profiles": "M22 12a10 10 0 1 1-20 0a10 10 0 1 1 20 0M16 9a4 4 0 1 1-8 0a4 4 0 1 1 8 0M5 19Q12 11 19 19",
    "Little": "M2 4h20v16H2Z M11 10h8v7h-8Z",
    "Passwords": "M12 12A6 6 0 1 0 8 8L2 14V21H7V18H10V15Z M16 6h1",
    "Privacy": "M6 13V6Q8 3 10 6V12V3Q12 1 14 3V12V5Q16 3 18 5V13V8Q21 6 21 9V15Q19 25 9 21L2 13Q1 10 4 11L6 13",
    "Extensions": "M3 4H9C8 -1 16 -1 15 4H20V10C25 9 25 17 20 16V21H14C15 15 8 15 9 21H3Z",
    "Sync": "M3 12A9 9 0 0 1 19 6L21 9M21 4V9H16M21 12A9 9 0 0 1 5 18L3 15M3 20V15H8",
    "About": "M2 20L10 5L14 12L17 8L23 20ZM6 13L10 11L13 14L16 13",
}
SETTINGS_REGISTRY = dict(zip(SETTINGS_PATHS, SETTINGS_PANES, strict=True))
UPDATE_READY = ("Ararat 1.4 is ready", "Restarting brings your windows back", "Restart to Update")
ABOUT_VERSION = "Version 1.3 · built on Chromium"


def settings_icon(p):
    return f'<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" stroke-linecap="round" aria-hidden="true"><path d="{SETTINGS_PATHS[p]}"/></svg>'


def settings_action(text, dest="", style="btn", label=""):
    name = escape(label or re.sub("<[^>]*>", "", text), quote=True)
    attrs = f'aria-label="{name}"'
    if not dest or dest.startswith("!"):
        return f'<span class="idle {style}" {attrs} data-note="{escape(dest[1:], quote=True)}">{text}</span>'
    return (
        f'<a class="hot {style}" href="#{dest.lstrip("~")}" {attrs} data-back="{int(dest.startswith("~"))}">{text}</a>'
    )


def settings_row(name, controls="", note="", hit=False):
    sub = f'<span class="sub">{note}</span>' if note else ""
    return f'<div data-name="Setting row" class="row{" hit" if hit else ""}"><div data-name="Label" class="label">{name}{sub}</div>{controls}</div>'


def settings_card(*rows):
    return '<div data-name="Group card" class="card" style="display:flex;flex-direction:column">' + "".join(rows) + "</div>"


def settings_toggle(name, on, dest, note=""):
    return settings_row(
        name,
        settings_action(
            f'<span data-name="Switch" class="track{" on" if on else ""}"><i></i></span>',
            dest,
            "switch" if dest else "switch disabled",
            re.sub("<[^>]*>", "", name) + (" on" if on else " off"),
        ),
        note,
    )


def settings_rail(pane, search, results=None, lights=None, interactive=True):
    rail = box(lights if lights is not None else window_lights(), "height:36px;align-items:center;margin-left:-10px")
    rail += search
    if results is not None:
        rail += results
    else:
        for key, (caption, _) in SETTINGS_REGISTRY.items():
            current = pane == key
            rail += settings_action(
                settings_icon(key) + caption,
                key if interactive and not current else "",
                "nav" + (" group" if key in ("Tabs", "Passwords", "About") else "") + (" selected" if current else ""),
            )
    return f'<div class="rail">{rail}</div>'


def settings_header(pane, previous="", forward="", hero=None, sub=None):
    name, subtitle = SETTINGS_REGISTRY[pane]
    if subtitle.startswith("SettingsModel"):
        subtitle = "Links other apps hand to Ararat follow these routes."
    nav = settings_action("‹", previous, "" if previous else "disabled", "Back") + settings_action(
        "›", forward, "" if forward else "disabled", "Forward"
    )
    header = (
        f'<div class="bar"><div data-name="History" class="pager">{nav}</div>{name if hero == "" else ""}</div>'
    )
    if hero is not False and hero != "":
        picture = settings_icon(pane) if hero is None else f'<div class="letter">{hero[0].upper()}</div>' if hero else ""
        header += f'<div data-name="Page heading" class="hero{" about" if pane == "About" else ""}">{picture}<div class="title">{"Ararat" if pane == "About" else hero or name}</div><div class="sub">{subtitle.strip(chr(34)) if sub is None else sub}</div></div>'
    return header


def settings_window(rail, header, body, edge="", dark=False):
    return f'<div class="e{" night" if dark else ""}">{rail}<div class="detail">{header}{body}{edge}</div></div>'


def settings_about(title, control, detail, automatic, credits, *, enabled=True, dev=False, system="!Outside Settings"):
    body = settings_card(settings_row(title, control, detail)) + settings_card(
        settings_toggle(
            "Check for updates automatically",
            enabled and not dev,
            automatic if not dev else "",
        )
    )
    body += settings_card(
        settings_row("Licence", settings_action("›", system, "", "Licence"), "GNU General Public License v3.0"),
        settings_row(
            "Source code",
            settings_action("›", "" if dev else system, "", "Source code"),
            "Unavailable for this build" if dev else "",
        ),
        settings_row(
            "Acknowledgements",
            settings_action("›", credits, "", "Acknowledgements"),
            "Chromium, Ardia, Cra and other open-source software",
        ),
    )
    return body


def settings_field(text, dest):
    return settings_action(text, dest, "field")


def settings_pick(text, dest):
    return settings_action(text + "　⌄", dest)


def settings_heading(text):
    return f'<div class="heading">{text}</div>'


def settings_general(*, default=False, new_window=False, quiet=False, suggestions=False,
                     make_default="", startup="", warn="", suggest="", import_target=None):
    return (
        settings_card(
            settings_row(
                "Default browser",
                "" if default else settings_action("Make Default", make_default),
                "Ararat is your default browser" if default else "Ararat opens links from other apps",
            )
        )
        + settings_card(
            settings_row(
                "When Ararat opens",
                settings_pick(
                    "Open a new window" if new_window else "Restore windows and tabs",
                    startup,
                ),
            ),
            settings_toggle("Warn before quitting", not quiet, warn),
        )
        + settings_card(
            settings_toggle(
                "Show search suggestions",
                suggestions,
                suggest,
                "Sends typed searches to your default search engine.",
            )
        )
        + (settings_card(
            settings_row(
                "Import from Arc",
                settings_action("Import…", import_target),
                "Bring your spaces, pinned and unpinned tabs, folders, favourites, and profile names.",
            )
        ) if import_target is not None else "")
    )


def settings_appearance(*, theme="Appearance", themes_enabled=False, new_tab=True, tooltips=True,
                        look_target="", tab_target="", tips_target="", look_label="Customize each space in Spaces"):
    themes = "".join(
        settings_action(s, v if themes_enabled and theme != v else "", "btn" + (" primary" if theme == v else ""))
        for s, v in [("System", "Appearance"), ("Light", "Light"), ("Dark", "Dark")]
    )
    return (
        settings_card(
            settings_row("Theme", themes, "Pages and settings follow it; a space’s Look can override the sidebar"),
            settings_row(
                "Look",
                settings_action("›", look_target, "", look_label),
                "Customize each space in Spaces",
            ),
        )
        + settings_heading("Sidebar")
        + settings_card(
            settings_toggle(
                "New Tab row",
                new_tab,
                tab_target,
                "Show “New Tab” under Today",
            ),
            settings_toggle(
                "Tooltips", tooltips, tips_target, "Show a row’s full title on hover"
            ),
        )
    )


def settings_space(name, *, previous="", following="", second="Grove", last=False, highlight=False,
                   rename="", icon_target="", clear="", delete="", look_target="", swatch="", look_label="Colour and texture"):
    style = f' style="background:{swatch}"' if swatch else ""
    chip = f'<span class="tile"{style}>◒</span>'
    pager = (
        '<div class="actions pages">'
        + settings_action("‹", previous, "" if previous else "disabled", "Previous space")
        + (
            "●"
            if last
            else settings_action("●" if name == "Harbor" else "○", previous, "", "Harbor")
            + settings_action("●" if name == second else "○", following, "", second)
        )
        + settings_action("›", following, "" if following else "disabled", "Next space")
        + "</div>"
    )
    body = (
        pager
        + settings_card(settings_row("Name", settings_field(name, rename), "This space"))
        + settings_card(settings_row("Icon", settings_field(name[0], icon_target) + settings_action("Clear", clear), "Choose one character · This space"))
        + settings_card(
            settings_row(
                "Look",
                settings_action(chip, look_target, "", look_label),
                "Colour and texture · This space",
                highlight,
            )
        )
        + settings_card(settings_row("Profile", "Studio", "Read-only · This space"))
    )
    body += settings_card(
        settings_row(
            "Delete Space",
            settings_action(
                "Delete Space",
                delete,
                "btn danger" + (" disabled" if last else ""),
            ),
            "The last space cannot be deleted." if last else "Move pinned and Today tabs to the Archive.",
        )
    )
    return body
