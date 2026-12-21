import re
import sys
from html import escape
from pathlib import Path

SPECS = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(SPECS))
sys.path.insert(0, str(SPECS.parent / ".specify/extensions/screen-flow/scripts/python"))
from screen_flow import Mock
from mock_tokens import (
    CHEVRON, FILL, FONT, GAP, MENU_INSET, MENU_RADIUS, OPTION_RADIUS, R,
    RELOAD_WIDTH, TEAL, TOGGLE_WIDTH, TOAST_TOKENS, favorite_columns, metric,
)
from mock_components import (
    toast as render_toast,
    CSS, appearance, badge, bottom_dock, box, center, column, header_button, icon,
    navigation, row, row_close, split_row, text, tile, window_lights,
)

m = Mock("sidebar", "Ararat sidebar", dict(canvas="#f1f3f3", fg="#182a2e", muted="#495d61",
         accent=TEAL, border="#c4cecf"), FONT, CSS, "2026-12-13T10:34:00Z", size=(748, 688))

DARK_SCREENS = {"Dark", "DenseDark", "SplitDark"}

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
    "Home":"SQ-1 · Default 173 pt. Three columns under SQ-3.",
    "Wide":"SQ-1 · The 240 pt reference width. Drag the edge to resize.",
    "Max":"SQ-2 · Keep the first control at x 80 pt and More 4 pt from the right.",
    "More":"SQ-2 · Keep the current 4 pt radius on the pressed button.",
    "W178":"SQ-3 · At 178 pt, the sidebar shows three equal tiles per row.",
    "Three":"SQ-3 · Three 50 pt tiles. The fourth slot stays empty.",
    "One":"SQ-3 · One 47 pt tile in the first of three slots.",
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
              W178="Three columns", More="Page menu", DataMenu="Site actions disabled", BusyMenu="Menu while loading",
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
    if not locked:
        links.extend((label,None,"Window controls belong to B") for label in ["Close window","Minimize","Zoom window"])
    buttons = window_lights()
    busy = s in ("Loading","Retry","TileLoading") or state in loading_base
    items = []
    if w >= TOGGLE_WIDTH:
        items.append(("Toggle Sidebar",None))
    items += [("Back","History" if s!="History" else None),("Forward","Header" if s=="History" else None)]
    if w >= RELOAD_WIDTH:
        items.append(("Stop","Stopped") if busy else ("Reload","Retry" if s=="Crashed" else reloads.get(s,"Loading")))
    items.append(("More",s+"Menu" if s+"Menu" in menus else {"Loading":"BusyMenu","Data":"DataMenu","NarrowKey":"NarrowMenu"}.get(s,"More")))
    for label,target in items:
        hovered = label=="Back" and s=="Tip"
        if hovered:
            target="History"
        disabled = label in ["Back","Forward"] and not target or not host and label in ["Back","Forward","Reload"]
        buttons += header_button(
            control, label, target, gap=0 if label==items[0][0] else 8 if w>=TOGGLE_WIDTH else 4,
            raised=s=="Loading", hovered=hovered, focused=label=="Toggle Sidebar" and s=="Focus",
            pressed=label=="More" and state in ["More","NarrowKey","BusyMenu","NarrowMenu","DataMenu","HomeMenu","MinMenu","W199Menu","EmptyMenu","HiddenEmptyMenu"] or label=="Back" and s=="Keys",
            disabled=disabled, reason="Unavailable" if disabled else "Sidebar visibility belongs to B",
        )
    return navigation(control, buttons, host)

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
            target = {"TileHover":"TilePress","TileRename":"Tiles","TileRead":None}.get(s,"TileLoading") if i==0 else None
            playback = None
            if s in ["Tiles","TileRead","TileLoading","TileHover","TilePress","TileFocus","TileRename"]:
                playback = {1:"Audio",3:"Muted"}.get(i)
            line+=tile(
                control, name, target, "H" if i==2 else badge(i), initial=i==2,
                edit=i==0 and s=="TileRename", focused=i==0 and s=="TileFocus",
                unread=i==0 and s in ["Tiles","TileHover","TilePress","TileFocus"],
                playback=playback, faded=i==0 and s=="One",
                reason="Other favourite destinations repeat the same flow",
            )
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

def split(s):
    triple = s in ["Triple","Middle","Third"]
    labels = ["Bay","Reef","Port"] if triple else ["Bay","Reef"]
    focus = {"Right":1,"Third":2,"Middle":1}.get(s,0)
    targets = ["Triple","Middle","Third"] if triple else ["Split","Right"]
    segments = [(label,"Focus "+label,None if i==focus and s!="Globe" else targets[i]) for i,label in enumerate(labels)]
    return split_row(control,segments,focus,unloaded=s=="Globe",loading=state in loading_base)

def pins(s):
    if s in ["Collapsed","CollapsedHover","Empty","Other","HiddenEmpty","NoPins","HiddenToday"]:
        return ""
    off = s in ["OffHover","Unloaded"]
    extra = ""
    if s in ["PinHover","OffHover"]:
        extra=row_close(control,"Archive Tab" if off else "Close Tab","Removed" if off else "Unloaded",pinned=not off)
    detail = {"Hint":"Double-click to rename","Away":"delta.test"}.get(s,"")
    content = "" if s=="Removed" else row(control, "Field log","PinRename" if s=="Hint" else "PinHover",badge(3),selected=s in ["Kept","Away","Hint","PinRename","PinHover"],fill="over" if extra else "",detail=detail,faded=off,extra=extra,edit=s=="PinRename")
    if s=="Kept":
        return content
    opened = s in ["Nested","Child","EmptyFolder"]
    folderTarget = {"Folder":"FolderPress","FolderHover":"FolderPress","Child":"Retained","Retained":"Child","Nested":"Folder","FolderRename":"Folder","EmptyFolder":"Folder"}.get(s,"Nested")
    content+=row(control, "Surveys",folderTarget,icon("Open" if opened else "Folder"),fill={"FolderHover":"over","FolderPress":"press"}.get(s,""),edit=s=="FolderRename")
    if s=="EmptyFolder":
        content+=box("No tabs",f"height:{metric('noTabsRowHeight')}px;font-size:{metric('secondaryFontSize')}px;padding-left:34px;align-items:center;color:var(--quiet)")
    if s in ["Nested","Child","Retained"]:
        content+=row(control, "Winter",None,icon("Open"),depth=1)+row(control, "Transects",None,icon("Open"),depth=2)
        content+=row(control, "Dune map","Child" if s=="Nested" else None,badge(2),depth=3,selected=s in ["Child","Retained"],fill="over")
    if s=="NewFolder":
        content+=row(control, "Untitled",None,icon("Folder"),edit=True)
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
        body+=row(control, "Ocean radio",None,badge(1),extra=speaker,selected=s in ["Audio","Muted","Source"])
    if s in ["Today","ClearPress","ClearHover","ClearFocus","Restored","NewHover","NewFocus","NewPress"]:
        return body+row(control, "Tide times","Selected",badge(1),faded=s=="Restored")+row(control, "Bay map","Read",badge(0),faded=s=="Restored")
    extra=""
    if s in ["Hover","Pressed","Selected","CloseKey"]:
        extra=row_close(control,"Archive Tab","Archived",style=";"+("background:var(--press)" if s=="CloseKey" else ""))
    if s!="Archived":
        symbol=icon("Warning") if s=="Crashed" else icon("Loading") if s in ["Loading","Retry"] or state in ["HomeLoading","MinLoading","W199Loading"] else badge(1)
        body+=row(control, "Tide times",{"Hover":"Pressed","Crashed":None,"Rows":"Hover"}.get(s,"Selected"),symbol,selected=s not in ["Hover","Rows","Pressed","Audio","Muted","Source","Child","Retained","PinHover","Away","Hint","PinRename","TileRead","TileLoading","Read","History"],fill={"Hover":"over","Pressed":"press"}.get(s,""),extra=extra,faded=s=="Crashed")
    unread=s in ["Rows","Hover","Pressed","Selected","CloseKey","Home","Wide","Dark","Min","W178","Max","W199","W200","W231","W232","PinHover","Unloaded","Removed","OffHover","PinRename"]
    dot = box("",f"width:{metric('unreadDotSize')}px;height:{metric('unreadDotSize')}px;margin-right:8px;background:var(--ink);border-radius:50%",name="Unread") if unread else ""
    body+=row(control, "Bay map","Read",badge(0),selected=s in ["Read","History","Archived"],extra=dot)
    if s in ["Rows","Hover","Pressed","Wide","Dark","Home","Min","W178","Selected","CloseKey","Archived","Read","Max","W199","W200","W231","W232","PinHover","Unloaded","Removed","OffHover","PinRename","Hint"]:
        body+=row(control, "Water survey","Split",badge(2),selected=s in ["Rows","Hover","Pressed"])
    return body

def dock(s,w):
    count = 12 if s in ["Dense","DenseDark"] else 1 if s in ["Single","SingleSpace"] else 5 if s in ["Dock","DockPress","DockHover","DockFocus","Other","Library","NewFolder"] else 3
    active = 1 if s in ["Other","Empty","HiddenEmpty"] else 0
    spaces=[]
    for i,letter in enumerate("CGNRTFWAPVKL"[:count]):
        extra={"DockHover":"background:rgba(0,0,0,.045)","DockFocus":"outline:3px solid var(--ring)","DockPress":"background:rgba(0,0,0,.078)"}.get(s,"") if i==1 else ""
        glyph = "✳" if s=="Icon" and i==0 else "W" if s=="Renamed" and i==0 else letter
        target="Dock" if i==0 and active else "DockPress" if i==1 and not active else None
        spaces.append(("Space "+letter,target,glyph,extra))
    return bottom_dock(control,w,spaces,active,library=("Library","Library"),add=("Add","Plus"),
        library_style="background:#2f6f73;color:white" if s=="Library" else "border:2px solid #2f6f73;border-right-color:transparent;border-radius:50%" if s=="Progress" else "",
        add_style="background:var(--press)" if state=="Plus" else "",
        layout="" if s in ["Media","Paused","Quiet"] else "margin-top:auto;")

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
        return render_toast("Tabs cleared",position,undo=lambda style:control("Undo","Restored","Undo",style))
    return ""

def render(state, group):
    global locked
    s=menus.get(state,loading_base.get(state,state))
    w=widths.get(s,240)
    dark=s in DARK_SCREENS
    style=appearance(dark)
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

m.question("SQ-1", "What width should the sidebar start at?", screens=["Home", "Wide"], decision="Start at 173 pt and show 240 pt separately.")
m.question("SQ-2", "How rounded should header buttons be on hover and press?", screens=["Header", "More", "Max"], decision="Keep a 4 pt corner radius for both fills.")
m.question("SQ-3", "How many columns should favourites use?", screens=["Home", "W178", "One", "Three"], decision="Use two columns below 173 pt, three from 173 pt and four from 228 pt. Reserve empty slots without drawing placeholders.")
m.question("SQ-4", "How much space should empty favourites and tile icons take?", screens=["Empty", "TileLoading"], decision="Leave an 8 pt gap when empty. Fit each 16 pt icon in a 20 pt box.")
m.question("SQ-5", "Should the tile fill change on hover, press or selection?", screens=["TileHover", "TilePress", "TileRead"], decision="Keep the label colour at 8% for all three. The URL field identifies the open page.")
m.question("SQ-6", "What replaces a missing image?", screens=["Globe", "Crashed", "Tiles"], decision="Use a globe on rows and an initial on tiles. Increase text contrast as needed.")
m.question("SQ-7", "How many rows can be selected at once?", screens=["Rows"], decision="Select one row. Multiple selection is deferred until after Phase 5.")
m.question("SQ-9", "How do I open a tab when New Tab is hidden?", screens=["Hidden", "Plus"], decision="Use ⌘T. The + menu lists only New Space followed by New Folder.")
m.question("SQ-10", "How should the dock distinguish the current space?", screens=["Dense", "DenseDark"], decision="Keep its glyph in the normal label colour and show dots for the rest. Use white at 55% in light mode and 10% in dark mode.")
m.question("SQ-11", "How should the space name look on hover?", screens=["Icon", "SpaceHover"], decision="Show the configured icon and a 16 pt disclosure control. Keep the name unfilled.")
m.question("SQ-12", "Where should the dock highlight sit?", screens=["Dock"], decision="Centre the 24 pt fill between the two 32 pt end buttons.")
m.question("SQ-13", "Where should the media card appear?", screens=["Media"], decision="Keep it in the sidebar above the dock.")
m.question("SQ-14", "Which shortcut clears Today by default?", screens=["Today"], decision="Leave Clear unassigned.")
m.question("SQ-15", "How should folders open and close?", screens=["Folder", "Nested"], decision="Show only the two states. Clicks toggle on release without animation. During a drag, expand after 600 ms of hover. Animate opening for 220 ms and closing for 140 ms unless Reduce Motion is on.")
m.question("SQ-16", "How do I close or rename a favourite?", screens=["TileMenu", "TileRename"], decision="Choose Close Tab in the tile menu to keep the favourite. Rename on the tile. Remove Favorite is separate.")

m.set_tokens(
    intro="Ararat AppKit values in points. SidebarMetrics and mock-values.json supply the mapped values. SQ-3 sets the grid and SQ-11 keeps the 16 pt disclosure. Label colours approximate the system appearance.",
    **TOAST_TOKENS,
)

def sheet(title, intro, states, draw, height):
    global state
    cells=""
    for state in states.split():
        s=menus.get(state,loading_base.get(state,state))
        w=widths.get(s,240)
        part=draw(s,w)
        caption=titles[state]+f" · {w} pt"
        sample=box(part,column+appearance(s in DARK_SCREENS)+f"width:{w}px;justify-content:center;min-height:64px;padding:10px 0","proto",title)
        cells+=box(box(caption,"font-size:13px;font-weight:500")+sample,column+"gap:8px")
    heading=box(title,"font-size:24px;font-weight:650")+box(intro,"max-width:76ch;font-size:15px;line-height:1.45")
    root=box(heading+box(cells,"flex-wrap:wrap;align-items:start;gap:24px"),column+f"gap:16px;padding:16px;width:{m.pw}px;box-sizing:border-box;font-family:{FONT};color:#182a2e")
    m.sheet("Parts-"+title.replace(" ","-"),title,root,height)

locked=True
sheet("Header","Buttons stay 24 pt square. More remains at the trailing edge as the host stretches. Reload appears at 200 pt and Toggle Sidebar at 232 pt.",
      "Min Home W199 W200 W231 W232 Header Max Tip Keys Focus NarrowKey More Loading Stopped History Empty Data Dark",
      lambda s,w: header(s,w,address(s)),1250)
sheet("Favourites","Each row reserves as many slots as fit at 47 pt or wider, from two to four. Empty slots keep their width. With no tiles the space name follows the field after 8 pt.",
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
