from html import escape

from mock_tokens import (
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
