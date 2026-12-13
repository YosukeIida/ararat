import re, sys
from pathlib import Path

sys.path.insert(0, str(next(p for p in Path(__file__).resolve().parents if (p / ".specify").is_dir())
                       / ".specify/extensions/screen-flow/scripts/python"))
from screen_flow import Mock

from html import escape

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from mock_tokens import (
    DARK, FONT, LIBRARY, PAGE_RESERVE, RAIL, MENU_INSET, MENU_RADIUS, OPTION_RADIUS, R, RELOAD_WIDTH, RING,
    TEAL, TILE, TOGGLE_WIDTH, TOKENS, UI, color, favorite_columns, metric,
)
from mock_components import (
    CSS, appearance, badge, bottom_dock, box, center, column,
    header_button, icon, navigation, paths, row as shared_row, split_row, text, tile, window_lights,
)

PRIMARY = color("CreateSpaceView.primaryFill", UI / "CreateSpaceView.swift")
LOOK = "#c0d9d7"
MENUS = ("#f4f5f6","#37343d")
INSET = metric("floatingInset")
PAGE = metric("cardInset")
CREATE_RADIUS = 9
CREATE_ERROR = "#a61b26"
WARNING = "#c07c12"
DARK_WARNING = "#3b3944"
MENU_SELECTION = "#076bd6"
RESTORE = "#1669ba"
DELETE = "#c32b31"
RAIL_TILE_WIDTH = metric("archiveRailContentWidth") - 2*metric("libraryContentInset")
RAIL_TILE_HEIGHT = int(re.search(r"static let railTileHeight: CGFloat = (\d+)", (UI / "LibraryView.swift").read_text())[1])
BUTTON = metric("libraryButtonSize")
ENTRY = metric("archiveRowPitch")-metric("archiveRowGap")
DOCK = int(metric("libraryButtonBottom")+BUTTON)
FOOTER = DOCK + int(metric("libraryContentInset"))
assert (LIBRARY, DOCK, FOOTER) == (417, 41, 53)
assert R == metric("createSpaceCardRadius") == 11

m = Mock("sidebar-state", "Ararat window states", dict(canvas="#f1f3f3", fg="#182a2e", muted="#495d61",
         accent=TEAL, border="#c4cecf"), FONT, CSS, "2026-12-13T12:00:00Z", size=(1000, 700))

flows = [
    ("Resize a window", [["Default","Docked","Wide"],["Minimum","Inactive","Narrow","MinDock"],[None,"Small","SmallLibrary"],[None,"Threshold","ExactLibrary"]]),
    ("Reveal the sidebar", [["Hidden","Dwell","Showing","Floating","Hiding"],["MinHidden","HiddenLibrary",None,"Held","FloatArchive"],["Reduced",None,None,"Instant"],["Night",None,None,"NightFloat"],[None,None,None,"FloatMenu"]]),
    ("Check header shortcuts", [["ReloadTip","Pressed"],["ToggleTip"],["BackTip"],["ForwardTip"]]),
    ("Enter fullscreen", [["Browser","Full","FullEdge","FullReading"],["Video","Page"],["Empty","EmptyFull"],["Unbound","EmptyFloat"]]),
    ("Page through spaces", [["First","Early","Late","Last","Pull","Ready","ExitPull"],[None,"Reverse",None,None,"Rebound"],["Before","Landed"]]),
    ("Create a space", [["Start","Blank","Named","Creating","Created"],["Plus",None,"HoverCreate","Failed","Retry"],["Spaces","FromArchive","PressCreate"],[None,"PullBlank","PullNamed"],["NightStart","NightBlank","NightName","NightCreated"],["NightPlus",None,"KeyCreate"]]),
    ("Drag a tab", [["Press","Copy","Root","Inside","Deep","Outdent","Pinned"],[None,None,"FolderTarget","Expanded","Filed"],[None,None,"Scroll","Scrolled"],["DarkPress","DarkCopy","DarkLine","DarkFolder","DarkSlot"]]),
    ("Drop on a tile or space", [["Slot","Tiled"],["ToSpace","Moved"],["Refused","Returning"]]),
    ("Arrange panes", [["DragPage","Half","Pair","Right","Grip","Frozen","Resized"],[None,None,"PaneMenu","Vertical","Three","Four"],[None,None,"Remote","Reclaim"],[None,None,"Missing"],[None,None,"NewPane"]]),
    ("Manage rows", [["Rows","TodayMenu","Move"],["DarkRows","DarkMenu"],[None,None,"Rename"],["SingleSpace","Disabled"],[None,"PinMenu","FavMenu"]]),
    ("Manage folders", [["FolderMenu","DeleteFolder","RemovedFolder"],["DarkFolderMenu"],["SpaceMenu"],["BlankMenu"]]),
    ("Find an archived tab", [["Browse","Archive","Results","NoMatch"],["DarkBrowse","DarkArchive"],[None,"HoverRow","Restored"],[None,"FocusRow","Deleted"],[None,"ArchivePlus"]]),
    ("Manage archived tabs", [["Multi","DeleteMany","Fewer"],["ErrorRow","DeleteError"],["ClearAll","Cleared"],["Retired","ChooseProfile","Recovered"],["ProfileList","LakeChoice","LakeRestored"]]),
    ("Retry history deletion", [["History","Failure","Retrying","Success"],["EmptyHistory","Dismissed","Silent","NewFailure"],["NoHistoryMatch","DarkFailure"],["ProfileWindows","ProfileRetry","ProfileClear"]]),
    ("Read a tooltip", [["Tips","LibraryTip","Command","Modifiers"],["DarkTips","DarkTip","DarkKeys"],["RowTip","CloseTip","CloseKey"],["TileTip","SpaceTip","PlusTip"]]),

]
titles = dict(Default="New window · 173 pt", Docked="Docked · 240 pt", Minimum="Minimum · 164 pt", Wide="Maximum · 500 pt",
    Small="Window · 600 pt", Threshold="Window · 667 pt", Narrow="Window · 700 pt", MinDock="Docked minimum · 490 pt",
    MinHidden="Hidden minimum · 260 pt", Dwell="Left edge · 150 ms", Showing="Spring · 0.15 s / 0.84",
    Floating="Look tint · 5 pt inset", Held="Mouse down outside panel", Hiding="Ease out · 90 ms",
    Reduced="Reduce Motion", Instant="No travel", Night="Hidden in dark appearance", NightFloat="Dark panel",
    Full="Browser fullscreen · engine hint", FullReading="Browser fullscreen · reading", FullEdge="Browser edge reveal", Page="Page fullscreen",
    Browser="Window controls", Video="Video player", Empty="No selection", Unbound="Library shortcut unbound",
    EmptyFull="Fullscreen without selection", EmptyFloat="Hidden without selection", FloatArchive="Floating Library",
    Early="Track · 35%", Late="Track · 65%", Reverse="Reverse · spring back", Pull="Pull · 110 pt", Ready="Release at 165 pt",
    ExitPull="Indicator exit · 70 ms", Before="Swipe before first space", Landed="Archive after settling",
    FromArchive="Create from Library", Failed="Name retained", Creating="Pending · 250 ms", Retry="Retry pending",
    Root="Root · x16", Inside="Field notes · x32", Deep="Surveys · x48", Outdent="Move left · x32",
    Expanded="Temporary expansion · 600 ms", Refused="Different profile · 35%", Returning="Return · 100 ms",
    Half="Right half target", Pair="Left pane focused", Right="Right pane focused", Frozen="Drag before release",
    Remote="Page in second window", Missing="Page unavailable", Four="Four narrow panes", Three="Three stacked panes",
    Archive="Archive · 417 pt", SmallLibrary="Narrow list · 350 pt", ExactLibrary="Full list · 417 pt", Multi="Two tabs in one entry",
    Failure="History not fully deleted", Retrying="Try Again pending", Silent="Automatic retry failed", ProfileWindows="Two Coast windows and one Lake window",
    Command="⌘ held", Modifiers="⇧⌘ held", Pressed="⌘R held", CloseKey="⌘W held", RowTip="Row URL · 1.6 s")
menus = dict(Plus="Start", NightPlus="NightStart", Spaces="Start", ArchivePlus="Archive", FloatMenu="Floating", PaneMenu="Pair",
    TodayMenu="Rows", Move="TodayMenu", PinMenu="Rows", FavMenu="Rows", FolderMenu="Rows", DeleteFolder="FolderMenu",
    SpaceMenu="Rows", BlankMenu="Rows", DarkMenu="DarkRows", DarkFolderMenu="DarkRows", Disabled="SingleSpace",
    DeleteMany="Multi", ClearAll="Archive", ChooseProfile="Retired", ProfileList="ChooseProfile", LakeChoice="ProfileList")
auto = dict(Dwell="Showing", Showing="Floating", Hiding="Hidden", Reverse="First", Rebound="Last", ExitPull="PullBlank",
    Creating="Failed", Retry="Created", Returning="Press", Scrolled="Copy", Reclaim="Pair", Retrying="Success",
    Dismissed="Silent", ProfileRetry="ProfileClear", DeleteError="ErrorRow", PressCreate="Creating")
entries = set("Default Hidden Reduced Night Browser Video Empty Unbound First Start NightStart Press DarkPress DragPage Remote Missing Rows DarkRows SingleSpace Browse DarkBrowse History EmptyHistory DarkFailure ProfileWindows Tips DarkTips".split())
libraries = dict(Archive="Browse", DarkArchive="DarkBrowse", Retired="Browse", SmallLibrary="Small", ExactLibrary="Threshold",
    FloatArchive="Floating", HiddenLibrary="Hidden", Landed="First", Results="Browse", NoMatch="Browse", HoverRow="Browse", FocusRow="Browse",
    Multi="Browse", Fewer="Browse", Deleted="Browse", Cleared="Browse", ErrorRow="Browse", DeleteError="Browse")
forms = set("ExitPull PullBlank PullNamed Blank Named Creating Failed Retry FromArchive NightBlank NightName HoverCreate PressCreate KeyCreate".split())
panes = set("Pair Right Grip Frozen Resized Vertical Three Four Remote Reclaim Missing NewPane".split())
drags = set("Copy Root Inside Deep Outdent FolderTarget Expanded Slot ToSpace Refused Returning Scroll Scrolled DarkCopy DarkLine DarkFolder DarkSlot Half".split())
floats = set("Showing Floating Hiding Instant Held NightFloat FullEdge EmptyFull EmptyFloat FloatArchive".split())
hidden = set("Hidden Reduced Night Dwell Full FullReading MinHidden Page".split())
tips = dict(LibraryTip=("Library","⇧⌘L"),Command=("Library","⇧⌘L"),Modifiers=("Library","⇧⌘L"),
    DarkTip=("Library","⇧⌘L"), DarkKeys=("Library","⇧⌘L"), RowTip=("tide.test/harbour",""), TileTip=("Atlas",""),
    SpaceTip=("Grove",""), PlusTip=("New Space",""), ReloadTip=("Reload","⌘R"), Pressed=("Reload","⌘R"),
    CloseTip=("Archive Tab","⌘W"), CloseKey=("Archive Tab","⌘W"), ToggleTip=("Toggle Sidebar","⌘S"),
    BackTip=("Back","⌘["), ForwardTip=("Forward","⌘]"))
widths = dict(Default=173, Minimum=164, Wide=500)
windows = dict(Narrow=700, MinDock=490, MinHidden=260, Small=600, SmallLibrary=600, Threshold=667, ExactLibrary=667, Four=740)
assert [metric(k) for k in ("minimumWidth","defaultWidth","maximumWidth","collapseX")] == [164,173,500,81]

def at(x,y,w,h):
    return f"position:absolute;left:{x}px;top:{y}px;width:{w}px;height:{h}px;"

def control(label, target, body="", style="", back=False, reason="Outside this example", cls="action"):
    if locked:
        return box(body,style,name=label)
    if not target:
        links.append((label,None,reason))
        return box(body,style,name=label)
    assert target != state
    links.append((label,"#"+target,"back") if back else (label,"#"+target))
    event = f"""oncontextmenu="location.hash='{target}';return false" """ if "right-click" in label else ""
    return f'<a class="hot" data-name="{escape(label)}" {event}href="#{target}" aria-label="{escape(label)}" data-kind="{cls}" style="display:flex;{style}">{body}</a>'

def action(label, body="", style="", **destinations):
    target=destinations.get(s)
    if target in menus and target not in ("Plus","ArchivePlus"):
        label+=" (right-click)"
    return control(label,target,body,style)

def lights():
    return window_lights(control,inactive=s in ("Inactive","Remote"),fullscreen={"Browser":"Full","Empty":"EmptyFull"}.get(s))

def header(host):
    def button(label, dest, body, style, **options):
        suffix=" (hover)" if s=="Tips" else " (⌘R)" if dest=="Pressed" else ""
        return control(label+suffix,dest,body,style,**options)

    buttons=lights() if s not in ("FullEdge","EmptyFull") else box("","width:80px")
    for name in (["Toggle Sidebar"] if w>=TOGGLE_WIDTH else [])+["Back","Forward"]+(["Reload"] if w>=RELOAD_WIDTH else [])+["More"]:
        target=None
        if name=="Toggle Sidebar":
            target=dict(Docked="Hidden",Empty="EmptyFloat",Floating="Docked",Tips="ToggleTip").get(s)
        elif s=="Tips":
            target={"Back":"BackTip","Forward":"ForwardTip","Reload":"ReloadTip"}.get(name)
        elif name=="Reload" and s=="ReloadTip":
            target="Pressed"
        gap=0 if name==("Toggle Sidebar" if w>=TOGGLE_WIDTH else "Back") else 8 if w>=TOGGLE_WIDTH else 4
        buttons+=header_button(button,name,target,gap=gap,pressed=s=="Pressed" and name=="Reload",
            hovered=s!="Pressed" and name==tips.get(s,("",))[0],disabled=not host and name in ("Back","Forward","Reload"),
            reason="Outside this example")
    return navigation(control,buttons,host)

def dock():
    target=libraries.get(s) or dict(Browse="Archive",DarkBrowse="DarkArchive",Small="SmallLibrary",Threshold="ExactLibrary",
        Floating="FloatArchive",Tips="LibraryTip",DarkTips="DarkTip",LibraryTip="Command",Command="Modifiers",DarkTip="DarkKeys").get(s)
    label={"Tips":"Library (hover)","DarkTips":"Library (hover)","LibraryTip":"Hold ⌘","Command":"Hold ⇧⌘","DarkTip":"Hold ⇧⌘"}.get(s,"Library")
    spaces=[]
    names=["Coast"] if s=="SingleSpace" else ["Coast","Grove"]
    if drag_scene or s in ("Browse","Restored","Recovered","LakeRestored") or libraries.get(s)=="Browse":
        names.append("Fjord")
    elif s in ("Created","NightCreated"):
        names.append("Ridge")
    active=2 if s in ("Created","NightCreated","LakeRestored") else progress
    for i,name in enumerate(names):
        style=""
        if s=="Refused" and i==2:
            style+="opacity:.35;cursor:not-allowed;"
        if s=="ToSpace" and i==1:
            style+="background:var(--press);outline:1.5px solid;"
        dest=None
        if i==1:
            dest=dict(Copy="ToSpace",ToSpace="Moved",Tips="SpaceTip",First="Last").get(s)
        if i==2 and s=="Copy":
            dest="Refused"
        suffix=" (drag over)" if s=="Copy" else " (release)" if s=="ToSpace" else " (hover)" if s=="Tips" else ""
        spaces.append((name+suffix,dest,name[0],style))
    add_label={"Tips":"New Space (hover)","NightStart":"New Space menu (right-click)"}.get(s,"New Space menu")
    add_target=dict(Start="Plus",Archive="ArchivePlus",Tips="PlusTip",NightStart="NightPlus").get(s)
    return bottom_dock(control,w,spaces,active,library=(label,target),add=(add_label,add_target),
        library_style="background:var(--ink);color:var(--panel)" if s in libraries else "",
        back=s in libraries,layout=f"height:{DOCK}px")

def row(label,mark,target=None,selected=False,level=0,extra="",gesture="",fill=""):
    editing=s=="Rename" and label=="Harbour"
    def item(title, dest, body, style, **options):
        if editing:
            return control("Cancel rename (Esc)","Rows",body,style,True)
        return control(title+gesture,dest,body,style)
    return shared_row(item,label,target,mark,selected=selected,depth=level,extra=extra,edit=editing,fill=fill)


def segments():
    items=[]
    for i,name in enumerate(labels):
        target=("PaneMenu" if i==0 else "Right") if s=="Pair" else "Pair" if s=="Right" and i==0 else None
        items.append((name,name+(" (right-click)" if target=="PaneMenu" else " segment"),target))
    return split_row(control,items,focus)

def listing(grove=False):
    if s in ("Created","NightCreated"):
        return box(box("Ridge","margin:8px 16px;font-weight:600")+row("New Tab",icon("Add")),column+f"width:{w}px")
    if s=="LakeRestored":
        return box(box("Fjord","margin:8px 16px;font-weight:600")+row("New Tab",icon("Add"))+row("Forecast",badge(3),selected=True),column+f"width:{w}px")
    tiles=""
    names=["Oak","Moss"] if grove else ["Atlas","Radio","Leaf","Journal"]
    slot=s in ("Slot","DarkSlot","Tiled")
    if slot:
        names.insert(1,"Harbour" if s=="Tiled" else "Drop here")
    cols=favorite_columns(w)
    for start in range(0,len(names),cols):
        line=""
        for i,name in enumerate(names[start:start+cols],start):
            target=None
            if i==0:
                target=dict(Rows="FavMenu",Tips="TileTip",Copy="Slot",DarkFolder="DarkSlot").get(s)
            if name=="Drop here":
                target="Tiled" if s=="Slot" else None
            if name=="Drop here":
                line+=control("Drop here (drag)" if target else name,target,"",center+f"flex:1;height:{TILE}px;border-radius:{R}px;background:var(--tile);outline:2px solid var(--ink);outline-offset:-2px",cls="tile")
                continue
            label=name+(" (right-click)" if target=="FavMenu" else " (hover)" if target=="TileTip" else " (drag)" if target else "")
            glyph=badge(0 if name=="Harbour" else (i+2 if grove else i-(slot and i>1)))
            line+=tile(control,label,target,glyph,reason="Outside this example")
        line+=box("","flex:1")*max(0,start+cols-len(names))
        tiles+=box(line,"gap:8px")
    result=box(tiles,column+"gap:8px;margin:0 8px 22px")
    result+=action("Space name",icon("Down")+("Grove" if grove else "Coast"),"height:31px;margin:0 16px;gap:6px;font-weight:500;align-items:flex-start",Floating="FloatMenu")
    if grove:
        result+=row("Tree index",badge(3))
    else:
        result+=row("Weather",badge(3),dict(Rows="PinMenu",SingleSpace="Disabled",Copy="Root").get(s),gesture=" (drag to boundary)" if s=="Copy" else " (right-click)" if s in ("Rows","SingleSpace") else "")
    if not grove and s!="RemovedFolder":
        expanded=s in ("Expanded","Filed")
        target=dict(Rows="FolderMenu",DarkRows="DarkFolderMenu",Copy="FolderTarget",DarkLine="DarkFolder",FolderTarget="Expanded",Root="Inside").get(s)
        result+=row("Field notes",icon("Open" if expanded or s in ("Inside","Deep","Outdent","Pinned") else "Folder"),target,
            gesture=" (right-click)" if s in ("Rows","DarkRows") else " (hold 600 ms)" if s=="FolderTarget" else " (drag)" if target else "",
            fill="press" if s in ("FolderTarget","DarkFolder","Expanded") or state in ("FolderMenu","DarkFolderMenu") else "")
        if expanded or s in ("Inside","Deep","Outdent","Pinned"):
            result+=row("Surveys",icon("Open" if s in ("Deep","Outdent") else "Folder"),dict(Expanded="Filed",Inside="Deep",Deep="Outdent",Outdent="Pinned").get(s),level=1,gesture=" (release)" if s in ("Expanded","Outdent") else " (drag)")
            if s in ("Deep","Outdent"):
                result+=row("Sand samples",badge(2),level=2)
            if s in ("Filed","Pinned"):
                result+=row("Harbour",badge(0),selected=True,level=1)
    result+=box(box("","height:1px;background:currentColor;opacity:.2;flex:1")+control("Clear",None,"Clear","font-size:12px;color:var(--quiet)"),"height:16px;align-items:center;gap:21px;margin:0 16px 0 10px")
    result+=row("New Tab",icon("Add"))
    if s in panes:
        result+=segments()
    elif grove:
        result+=row("Canopy",badge(2),selected=True)
    elif history:
        result+=row("History",icon("Globe"),selected=True)
    elif s not in ("Pinned","Filed","Tiled","Moved"):
        target=dict(Press="Copy",DarkPress="DarkCopy",Rows="TodayMenu",DarkRows="DarkMenu",Tips="RowTip",Refused="Returning",Scroll="Scrolled").get(s)
        gesture=" (right-click)" if s in ("Rows","DarkRows") else " (hover)" if s=="Tips" else " (release)" if s=="Refused" else " (drag 3 pt)" if target else ""
        close=""
        if s in ("Tips","CloseTip","CloseKey"):
            close=action("Archive Tab (hover or ⌘W)","×",center+"width:24px;height:24px;border-radius:5px;"+("background:var(--press)" if s=="CloseKey" else ""),Tips="CloseTip",CloseTip="CloseKey")
        result+=row("Harbour",badge(0),not empty and target,not empty and s not in ("Restored","Recovered","LakeRestored","Half"),extra=close,gesture=gesture,fill="drag" if (s in drags and s!="Half") or s in ("Press","DarkPress") else "")
    if s=="Recovered":
        result+=row("Forecast",badge(3),selected=True)
    if s=="Restored":
        result+=row("Wind map",badge(4),selected=True)
    if s in ("DragPage","Half"):
        result+=row("Reef",badge(1),"Half" if s=="DragPage" else None,gesture=" (drag onto right half)",fill="drag" if s=="Half" else "")
    if drag_scene and s!="Half":
        result+=row("Weather report",badge(3),selected=s=="Moved")
        for i in range(7):
            result+=row(f"Station {i+1}",badge(i))
    return box(result,column+f"width:{w}px;"+("transform:translateY(-55px)" if s=="Scrolled" else ""))

def viewport():
    if s in ("Early","Late","Reverse"):
        return box(box(listing()+listing(True),f"transform:translateX(-{w*progress}px)"),"overflow:hidden;flex:1;min-height:0")
    content=listing(progress==1)
    if s=="Before":
        content=box(archive(417,True)+content,"transform:translateX(-310px)")
    return box(content,"overflow:hidden;flex:1;min-height:0;"+("transform:translateX(-18px)" if s in ("Pull","Ready") else ""))

paths.update(Person="M8 7a4 4 0 1 0 8 0 4 4 0 1 0-8 0M4 21a8 7 0 0 1 16 0",
    Bin="M3 6h18M9 6V3h6v3M6 6l1 15h10l1-15M10 10v7M14 10v7", Restore="M9 4L3 10l6 6M4 10h10q7 0 7 10",
    Archive="M3 3h18v5H3zM5 8v13h14V8M10 12h4", Downloads="M12 3v13M6 10l6 6 6-6M4 20h16")

def form():
    blank=s in ("PullBlank","Blank","NightBlank","ExitPull","FromArchive")
    pending=s in ("Creating","Retry")
    caption=f"font-size:{metric('createSpaceCaptionSize')}px;"
    body=box("Create a Space",f"font-size:{metric('createSpaceHeadingSize')}px;font-weight:600",name="Heading")
    body+=box("Keep related tabs together.",caption+"color:var(--quiet);margin-bottom:12px",name="Description")
    card=f"padding:0 {metric('createSpaceCardInset')}px;border-radius:{R}px;background:var(--field);"
    body+=action("Name (type Ridge)" if blank else "Name (Tab)", "Name" if blank else "Ridge",card+f"align-items:center;height:{metric('createSpaceFieldHeight')}px;"+("color:var(--quiet)" if blank else ""),PullBlank="PullNamed",Blank="Named",NightBlank="NightName",FromArchive="Named",Named="KeyCreate")
    body+=box(box("Profile",caption+"color:var(--quiet)")+box(icon("Person",14)+"Coast","align-items:center;gap:6px"),card+column+f"gap:6px;justify-content:center;height:{metric('createSpaceProfileHeight')}px",name="Current profile")
    if s=="Failed":
        body+=box("The space couldn’t be created. Try again.",f"font-size:12px;color:{CREATE_ERROR}")
    primary=icon("Loading",14)+"Creating…" if pending else "Create Space"
    style=center+f"gap:{metric('createSpaceSpinnerGap')}px;margin-top:auto;height:{metric('createSpaceButtonHeight')}px;border-radius:{CREATE_RADIUS}px;background:{PRIMARY};color:white;"
    style+=dict(HoverCreate="filter:brightness(1.5)",PressCreate="filter:brightness(.65)",KeyCreate="outline:3px solid var(--ring)").get(s,"")
    body+=action("Create Space"+dict(Named=" (hover)",HoverCreate=" (press)",KeyCreate=" (Return)").get(s,""),primary,style+("opacity:.4" if blank or pending else ""),Named="HoverCreate",HoverCreate="PressCreate",KeyCreate="Creating",Failed="Retry",PullNamed="Created",NightName="NightCreated")
    body+=control("Cancel (Esc)",None if pending else "NightStart" if dark else "Last" if s in ("PullBlank","PullNamed") else "Browse" if s=="FromArchive" else "Start","Cancel",center+"height:24px;"+("opacity:.4" if pending else ""),True)
    return box(body,column+f"padding:{metric('createSpaceTopInset')}px {metric('createSpaceInset')}px {metric('createSpaceInset')}px;gap:{metric('createSpaceGap')}px;flex:1",name="Create a Space")

def archive(width,partial=False):
    rail=""
    for name in ("Archive","Downloads"):
        style=center+column+f"gap:8px;width:{RAIL_TILE_WIDTH}px;height:{RAIL_TILE_HEIGHT}px;border-radius:{R}px;"
        if name=="Archive":
            style+="background:"+("rgba(255,255,255,.13)" if dark else "white")
        rail+=control(name,None,icon(name,22)+name,style,reason="Selected" if name=="Archive" else "Downloads in C")
    rail=box(rail,column+f"width:{RAIL}px;border-right:1px solid #8885;padding:46px 12px 0;gap:20px",name="Library rail")
    query=dict(Results="wind",NoMatch="windmill").get(s)
    search=action("Search Archived Tabs (type)",text(query or "Search Archived Tabs","color:var(--quiet)"),f"height:{metric('archiveSearchHeight')}px;align-items:center;padding:0 10px;border-radius:{R}px;background:var(--field);"+("outline:3px solid var(--ring);" if query else ""),Archive="Results",Results="NoMatch",NoMatch="Archive")
    records=[("Today","Wind map","wind.test/chart"),("Today","Tides · Shoals","bay.test · reef.test"),("Yesterday","Shore walk","path.test/walk"),("Dec 10, 2026","Forecast","weather.test/wind")]
    items=""
    day=None
    for i,(date,title,url) in enumerate(records):
        if s in ("NoMatch","Cleared") or (query and query not in (title+url).lower()) or (s=="Deleted" and i==0) or (s=="Fewer" and i==1):
            continue
        if date!=day:
            items+=box(date,"height:32px;align-items:center;padding:0 8px;font-size:12px;font-weight:600;color:var(--quiet)")
            day=date
        hover=(s in ("HoverRow","DarkArchive","FocusRow") and i==0) or (s=="Retired" and i==3) or (s=="Multi" and i==1) or (s in ("ErrorRow","DeleteError") and i==2)
        content=badge(i)+box(text(title)+text(url,f"font-size:{metric('archiveURLSize')}px;color:var(--quiet)"),column+"gap:4px;flex:1;min-width:0")
        target=["HoverRow","Multi","ErrorRow","Retired"][i] if s=="Archive" else None
        if i==0 and s=="HoverRow":
            target="FocusRow"
        body=control(title+(" (focus)" if target=="FocusRow" else " (hover)" if target else ""),target,content,"align-items:center;gap:8px;min-width:0;flex:1")
        if hover:
            for name,glyph,dest in [("Delete Permanently","Bin",dict(Multi="DeleteMany",HoverRow="Deleted",ErrorRow="DeleteError").get(s)),("Restore to a Profile" if s=="Retired" else "Restore Tab","Restore","ChooseProfile" if s=="Retired" else "Restored" if s in ("FocusRow","HoverRow") else None)]:
                body+=control(name,dest,icon(glyph),center+"height:24px;width:24px")
        style="background:var(--tile);" if hover else ""
        if s=="FocusRow" and hover:
            style+="outline:3px solid var(--ring);outline-offset:-3px;"
        items+=box(body,f"height:{ENTRY}px;margin:{metric('archiveRowGap')/2}px 0;align-items:center;padding:0 8px;border-radius:{metric('archiveRowRadius')}px;"+style,name=title+" entry")
    if not items:
        items=box("No matching tabs" if query else "No archived tabs",center+"flex:1")
    rows=box(items,column+"margin:8px 0;min-height:0;flex:1;overflow:hidden")
    foot=control("Exit Library",libraries.get(s),icon("Back"),center+"width:32px;height:32px",True)
    foot+=action("Clear Archive…","Clear Archive…",center+"height:32px;margin-left:auto;font-size:13px;"+("opacity:.35" if s=="Cleared" else ""),Archive="ClearAll")
    listing=box(search+rows+box(foot,"height:32px",name="Archive footer"),column+f"padding:46px 12px {FOOTER}px;flex:1;min-width:0",name="Archive list")
    return box(rail+listing,f"width:{width}px;height:100%;background:var(--panel)",name="Library")+("" if partial else box(lights(),"position:absolute;top:0;left:0")+box(dock(),"position:absolute;bottom:0;left:0;right:0;flex-direction:column"))

def banner(active=True):
    title=box("History not fully deleted","font-weight:600;font-size:12px")
    message=box("Some history files could not be removed. Ararat will try again.","font-size:11px;color:var(--quiet)")
    retry=control("Try Again",dict(Failure="Retrying",NewFailure="Retrying",ProfileWindows="ProfileRetry").get(s) if active else None,"Try Again",center+"margin-top:6px;padding:3px 8px;background:var(--tile);border-radius:10px;font-size:12px;font-weight:600;align-self:flex-start")
    close=control("Dismiss warning","Dismissed" if s=="Failure" else None,"×",center+"width:24px;height:24px")
    return box(box(icon("Warning"),f"color:{WARNING};margin:0 8px")+box(title+message+retry,column+"flex:1;min-width:0;gap:2px")+close,"margin:0 8px 8px;padding:8px 4px 8px 0;border-radius:11px;background:"+(DARK_WARNING if dark else "white"),name="History warning")

def history_page():
    top=box("History","font-size:18px;font-weight:550")
    top+=action("Search history (type or clear)", "orchid" if s=="NoHistoryMatch" else "Search history","height:38px;align-items:center;background:#e6effa;border-radius:20px;flex:1;padding-left:20px",History="NoHistoryMatch",NoHistoryMatch="History")
    side=box("History","color:#265796;font-weight:600")+box("Tabs from other devices")
    side+=action("Delete browsing data (deletion fails)", "Delete browsing data","height:44px;align-items:center", History="Failure",Silent="NewFailure")
    items=""
    if s in ("NoHistoryMatch","EmptyHistory","Success"):
        items=box("No search results found" if s=="NoHistoryMatch" else "Your browsing history appears here",center+"height:280px")
    else:
        items=box("Today · Sunday, December 13, 2026","font-weight:600;margin-bottom:16px")
        for i,name in enumerate(("Harbour","Reef","Wind map","Canopy","Weather")):
            items+=box(f"□　10:{52-i*7:02d}"+badge(i)+name+text(name.lower().split()[0]+".test","color:#526578"),"height:48px;align-items:center;gap:14px")
    return box(top,"align-items:center;gap:80px")+box(box(side,column+"width:170px;gap:24px")+box(items,column+"flex:1;min-width:0"),"gap:20px;padding-top:40px")

def article(i):
    name=labels[i]
    if s in ("Video","Page"):
        return box(box("◯","font-size:138px;color:#b5e9db")+box("Harbour at dusk","font-size:26px")+action("Video fullscreen","⛶","position:absolute;right:22px;bottom:16px;font-size:30px",Video="Page",Page="Video"),column+center+"flex:1;color:white;background:linear-gradient(170deg,#283950,#47757a 60%,#142f3d)")
    if s=="NewPane" and i==1:
        return ""
    if s=="Missing" and i==1:
        return box("Page unavailable",center+"flex:1;color:#536371")
    rgb=["#245b65","#974933","#45663f","#515e91","#805077"][i]
    content=box("FIELD JOURNAL","font-weight:700;letter-spacing:2px;font-size:10px")
    content+=box(name,"font:600 clamp(20px,2.6vw,36px) Georgia;overflow-wrap:anywhere")
    content+=box("","height:126px;border-radius:9px;background:radial-gradient(circle at 68% 32%,#fff8da 0 15px,transparent 16px),linear-gradient(155deg,transparent 55%,"+rgb+" 56%),linear-gradient(20deg,#87baba 42%,#dbe9e8 43%)")
    if len(labels)<4:
        content+=box(["The tide turns just before sunrise. Follow the sheltered path along the western shore.","A line of pale rocks marks the edge of the reef.","The canopy closes above the trail.","Notes from the north shore."][i],"font:16px/1.65 Georgia")
    body=box(content,column+f"padding:48px 8%;gap:22px;flex:1;color:{rgb};"+("filter:blur(6px)" if s=="Remote" and i==1 else ""))
    if s=="Remote" and i==1:
        body+=box("Shown in another window",center+"position:absolute;inset:0;background:#fffc;font-weight:600")
    return body

def keycaps(keys,pressed=""):
    caps=""
    for key in keys:
        fill=f"background:rgba({'255,255,255' if dark else '0,0,0'},.18);transform:translateY(1px)" if key in pressed else "background:var(--tile)"
        caps+=box(key,center+"height:18px;min-width:18px;padding:0 3px;border-radius:4px;font-size:11px;font-weight:500;"+fill)
    return box(caps,"gap:3px","keycaps")

def page_area():
    if empty:
        body=""
        for label,keys in [("New Tab","⌘T"),("Open Library","⇧⌘L")]:
            if s!="Unbound" or label=="New Tab":
                body+=control(label,None,keycaps(keys)+label,"gap:10px;font-size:13px;align-items:center")
        return box(body,column+center+"gap:10px;flex:1;border-radius:11px;"+("background:#242527;color:#ddd" if dark else "background:white;color:#53606b"))
    if s in forms:
        return box("","flex:1;border-radius:11px;background:white")
    vertical=s in ("Vertical","Three")
    pages=""
    for i,name in enumerate(labels):
        if i:
            grip=box("",("height:2px;width:32px" if vertical else "height:32px;width:2px")+";background:#697b80;border-radius:4px") if s in ("Grip","Frozen") else ""
            pages+=action("Divider (hover, drag, release)",grip,center+("height:10px" if vertical else "width:10px"),Right="Grip",Grip="Frozen",Frozen="Resized")
        dest=None
        if s=="Pair" and i==1:
            dest="Right"
        if s=="Right" and i==0:
            dest="Pair"
        if s=="Remote" and i==1:
            dest="Reclaim"
        body=history_page() if history else article(i)
        if s=="Frozen":
            body=box(body,column+"width:370px;height:100%")
        style=column+"position:relative;overflow:hidden;background:white;min-width:0;min-height:0;color:#243342;"
        if s!="Page":
            style+="border-radius:11px;"
        if s in ("Frozen","Resized"):
            style+=f"flex:{[4,3][i]};"
        else:
            style+="flex:1;"
        if s in panes and i==focus:
            style+="outline:2px solid var(--ink);outline-offset:-2px;"
        if history:
            style+="padding:24px;"
        pages+=control("Activate original window" if s=="Remote" else "Page "+name,dest,body,style,cls="page") if dest else box(body,style,name="Page "+name)
    return box(pages,"flex:1;min-width:0;"+(column if vertical else ""),name="Page frames")

def menu(sample=False):
    back=menus[state]
    if state in ("Move","DeleteFolder"):
        back="Rows"
    scrim="position:absolute;inset:0;background:#10181918"
    body="" if sample else box("",scrim)
    if state in ("ChooseProfile","ProfileList","LakeChoice"):
        style=center+"height:32px;border-radius:8px;"
        card=column+("" if sample else "position:absolute;left:355px;top:244px;")+"background:#efefef;color:#202325;padding:24px;gap:14px;width:290px;border-radius:14px;box-shadow:0 12px 32px #0004"
        title=box("Choose a Profile to Restore Into","font-weight:650")
        if state=="ProfileList":
            body+=box(title+box("Coast",style)+box("Restore",style)+box("Cancel",style),card)
            body+=control("Dismiss","ChooseProfile","","position:absolute;inset:0",True)
            options=control("Coast","ChooseProfile","✓　Coast",style,True)+control("Lake","LakeChoice","Lake",style)
            if sample:
                return box(options,column+"width:240px;padding:6px;border-radius:10px;background:white",name="Profiles")
            return body+box(options,column+"position:absolute;left:379px;top:292px;width:240px;padding:6px;border-radius:10px;background:white;box-shadow:0 6px 20px #0003")
        picker=control("Profile","ProfileList" if state=="ChooseProfile" else None,"Lake　⌄" if state=="LakeChoice" else "Coast　⌄",center+"background:white;width:240px;height:26px;border-radius:6px")
        actions=control("Restore","Recovered" if state=="ChooseProfile" else "LakeRestored","Restore",style+f"background:{RESTORE};color:white")+control("Cancel (Esc)","Retired","Cancel",style+"background:white",True)
        return body+box(title+picker+actions,card)
    if state in ("DeleteFolder","DeleteMany","ClearAll"):
        title,detail,button,dest={
            "DeleteFolder":("Delete your “Field notes” folder?","Deleting this folder will archive the tabs inside it.","Delete Folder","RemovedFolder"),
            "DeleteMany":("Delete 2 tabs permanently?","This cannot be undone.","Delete Tabs","Fewer"),
            "ClearAll":("Clear Archive?","All archived tabs in this profile will be permanently deleted. This cannot be undone.","Clear Archive","Cleared")}[state]
        style=center+"height:32px;border-radius:8px;"
        actions=control(button,dest,button,style+f"background:{DELETE};color:white")+control("Cancel",back,"Cancel",style+"background:white",True)
        return body+box(box(title,"font-weight:650")+detail+actions,column+("" if sample else "position:absolute;left:340px;top:20px;")+"background:#efefef;color:#202325;padding:24px;gap:14px;width:320px;border-radius:14px;box-shadow:0 12px 32px #0004")
    body="" if sample else control("Dismiss",back,"",scrim,True)
    plus="New Space|New Folder"
    today="Copy Link|Share|Rename…|Duplicate|Add Split View|Move to|Archive Tab|!Archive Tabs Below"
    pin="Copy Link|Rename…|Duplicate|Add Split View|Edit Pinned Page|Move to|Close Tab|Remove Pin"
    folder="New Nested Folder…|Rename…|Duplicate|Move to|Delete"
    space="Rename Space…|Edit Look…|Space Settings…||New Folder||Delete Space…"
    specs=dict(NightPlus=(195,594,plus),Plus=(195,594,plus),ArchivePlus=(370,594,plus),Spaces=(409,25,"New Space…|Rename Space||Next Space|Previous Space"),
        TodayMenu=(156,338,today),DarkMenu=(156,338,today),PinMenu=(128,204,pin),Disabled=(128,204,pin.replace("Move to","!Move to")),
        FavMenu=(35,120,"Copy Link|Rename…|Move to|Close Tab|Remove Favorite"),FolderMenu=(150,247,folder),DarkFolderMenu=(150,247,folder),
        SpaceMenu=(94,494,space),FloatMenu=(110,187,space),BlankMenu=(126,450,"New Folder"),
        PaneMenu=(65,351,"!Move Left|Move Right||Add Right Split|Add Left Split|Separate Tab from Split|Convert to Vertical Split View||Close Pane"),
        Move=(416,471,"Grove|New Space…"))
    targets={("NightPlus","New Space"):"NightBlank",("Plus","New Space"):"Blank",("ArchivePlus","New Space"):"FromArchive",("Spaces","New Space…"):"Blank",
        ("FolderMenu","Delete"):"DeleteFolder",("TodayMenu","Rename…"):"Rename",("TodayMenu","Move to"):"Move",("TodayMenu","Add Split View"):"NewPane",
        ("PaneMenu","Convert to Vertical Split View"):"Vertical"}
    for key in (["TodayMenu","Move"] if state=="Move" and not sample else [state]):
        x,y,items=specs[key]
        rows=""
        for raw in items.split("|"):
            if not raw:
                rows+=box("","height:1px;margin:4px 10px;background:#8886")
                continue
            label=raw.lstrip("!")
            suffix={"Move to":"›","Close Tab":"⌘W","Close Pane":"⌘W","Previous Space":"⌥⌘←","Next Space":"⌥⌘→"}.get(label,"")
            style=f"height:26px;align-items:center;justify-content:space-between;padding:0 10px;border-radius:{OPTION_RADIUS}px;"
            if raw.startswith("!"):
                style+="opacity:.4;"
            if (key!=state and label=="Move to") or (state=="DarkMenu" and label=="Duplicate"):
                style+=f"background:{MENU_SELECTION};color:white;"
            dest=targets.get((key,label)) if key==state else None
            rows+=control(label,dest,label+box(suffix),style,reason="Disabled" if raw.startswith("!") else "Command result outside example",cls="option")
        position="" if sample else f"position:absolute;left:{x}px;top:{y}px;"
        body+=box(rows,column+position+f"width:264px;padding:{MENU_INSET}px;outline:1px solid #8885;box-shadow:0 8px 24px #0003;border-radius:{MENU_RADIUS}px;background:var(--menu);font-size:14px",name=key)
    return body

def tooltip(sample=False):
    label,keys=tips[s]
    pressed=dict(Command="⌘",Modifiers="⇧⌘",DarkKeys="⇧⌘",Pressed="⌘R",CloseKey="⌘W").get(s,"")
    caps=keycaps(keys,pressed)
    x,y={"Library":(12,618),"New Space":(170,618),"Grove":(99,618),"Atlas":(35,141),"tide.test/harbour":(112,407),"Archive Tab":(187,408)}.get(label,(82,42))
    position="" if sample else f"pointer-events:none;position:absolute;left:{x}px;top:{y}px;"
    return box(label+(box(caps,"margin-left:12px",name="Shortcut") if caps else ""),center+position+"height:28px;padding:0 10px;border-radius:14px;background:var(--menu);box-shadow:0 2px 9px #0003;font-size:12px;font-weight:500",name="Tooltip")

def drag(sample=False):
    passthrough="" if sample else "pointer-events:none;"
    y=dict(Root=190,Inside=271,Deep=313,Outdent=354,Slot=102,DarkSlot=102,ToSpace=604,Refused=607,Scroll=629,Scrolled=629,
        Half=319,FolderTarget=234,Expanded=235,DarkLine=272,DarkFolder=235,Returning=488).get(s,335)
    x=730 if s=="Half" else 70
    result=""
    if s=="Half":
        result=control("Release in right half","Pair","",at(620,10,370,680)+"border-radius:11px;background:#2f6f7333;border:2px solid var(--ink)")
    if s in ("Scrolled","Scroll"):
        result+=box("",at(8,190,224,1)+"background:#8888")
    copy=badge(1 if s=="Half" else 0)+("Reef" if s=="Half" else "Harbour")
    if s=="Refused":
        copy+="　⊘"
    result+=box(copy,at(x,y,224,36)+passthrough+"align-items:center;gap:10px;padding:0 10px;border-radius:11px;background:var(--menu);box-shadow:0 5px 13px #0004",name="Drag copy")
    if s in ("Root","Inside","Deep","Outdent","DarkLine"):
        start=dict(Root=16,Deep=48).get(s,32)
        result+=box(box("","width:7px;height:7px;border:2px solid;border-radius:50%")+box("","flex:1;height:2px;background:currentColor"),at(start,y,w-12-start,7)+passthrough+"align-items:center;opacity:.95",name="Insertion line")
    return result

def gestures():
    zones={
        "Default":[("Resize to 164","Minimum",w-22,80,44,200),("Resize to 240","Docked",w-22,320,44,280)],
        "Minimum":[("Resize to 173","Default",w-22,106,44,330),("Drag below x81","Hidden",w-22,470,44,170)],
        "Docked":[("Resize to 500","Wide",218,180,44,290),("Deactivate window","Inactive",300,0,420,44),
                  ("Resize to 700","Narrow",956,80,44,120),("Resize to 667","Threshold",956,224,44,120),("Resize to 600","Small",956,374,44,120)],
        "Inactive":[("Activate window","Docked",250,10,600,600)],"Narrow":[("Resize to minimum","MinDock",656,100,44,440)],
        "Hidden":[("Rest within 5 pt","Dwell",0,0,44,700),("Shrink window","MinHidden",956,0,44,700),("Open Library (⇧⌘L)","HiddenLibrary",65,0,740,44)],
        "Reduced":[("Left edge","Instant",0,0,44,700)],"Night":[("Left edge","NightFloat",0,0,44,700)],
        "Floating":[("Leave panel","Hiding",325,0,660,310),("Hold mouse down and leave","Held",325,330,660,360)],
        "Held":[("Release mouse","Hiding",325,0,660,690)],"Instant":[("Leave panel","Reduced",325,0,660,690)],
        "NightFloat":[("Leave panel","Night",325,0,660,690)],"Full":[("Left edge","FullEdge",0,0,44,700),("Exit fullscreen","Browser",100,0,900,70)],
        "FullReading":[("Left edge","FullEdge",0,0,44,700),("Exit fullscreen","Browser",100,0,900,70)],
        "FullEdge":[("Leave panel","FullReading",323,80,677,620),("Exit fullscreen","Browser",300,0,700,70)],
        "EmptyFull":[("Exit fullscreen","Empty",300,0,700,70)],
        "First":[("Swipe toward Grove","Early",8,180,224,185),("Swipe or wheel before Coast","Before",8,370,224,240)],
        "Before":[("Release before Coast","Landed",0,105,230,480)],"Early":[("Continue swipe","Late",0,140,230,220),("Reverse","Reverse",0,380,230,230)],
        "Late":[("Release at rest","Last",0,140,230,420)],"Last":[("Pull past Grove","Pull",0,133,230,460)],
        "Pull":[("Keep pulling","Ready",0,133,230,245),("Release early","Rebound",0,400,230,200)],"Ready":[("Release","ExitPull",0,133,230,460)],
        "Rows":[("Empty area (right-click)","BlankMenu",8,450,220,150),("Coast dock (right-click)","SpaceMenu",83,650,44,44)],
        "Copy":[("Hold over bottom 24 pt","Scroll",8,615,220,44)],"Vertical":[("Add pane beside focused pane","Three",8,333,115,44)],
        "Three":[("Convert and add fourth pane","Four",8,333,115,44)],
        "DarkCopy":[("Drag to nested boundary","DarkLine",10,267,220,44)]}
    result=""
    for name,target,x,y,width,height in zones.get(s,[]):
        result+=control(name,target,"",at(x,y,width,height))
    return result

def panel():
    if s in forms:
        content=form()+box(lights(),"position:absolute;top:0;left:0")
    elif s in libraries:
        content=archive(w)
    else:
        content=header(host)+viewport()+(banner() if s in ("Failure","Retrying","DarkFailure","NewFailure") else "")+dock()
    style=column+f"width:{w}px;overflow:hidden;background:var(--panel);position:relative;"
    if s in floats:
        x=dict(Showing=-98,Hiding=-136).get(s,INSET)
        shadow="34px #0009" if dark else "30px #0003"
        style+=f"position:absolute;left:{x}px;top:{INSET}px;bottom:{INSET}px;border-radius:{R}px;box-shadow:0 0 {shadow},0 2px 6px #0003;outline:1px solid #8888;outline-offset:-1px;"
    if s in ("Pull","Ready","ExitPull"):
        ready=s!="Pull"
        content+=box(icon("Add",20),at(229 if s=="ExitPull" else 198,335,30,30)+center+"border-radius:50%;outline-offset:2px;outline:2px solid white;"+("color:var(--ink);background:white" if ready else "color:white;background:var(--ink);outline-style:dashed"))
    return box(content,style,"rail","Floating panel" if s in floats else "Docked panel")

def profiles():
    content=""
    for i,label in enumerate(["Coast · 1","Coast · 2","Lake"]):
        card=box(label,"padding:14px;font-weight:600")+box("History","margin:8px;background:white;border-radius:11px;padding:12px;flex:1")
        if i<2 and s!="ProfileClear":
            card+=banner(i==0)
        content+=box(card+dock(),column+"width:240px;height:490px;background:var(--panel);border-radius:11px;box-shadow:0 6px 20px #0002")
    return box(content,center+"gap:28px;flex:1")

def prepare():
    global s,locked,w,progress,dark,drag_scene,host,history,labels,focus,empty
    s=state
    while s in menus:
        s=menus[s]
    locked=state in menus or state in auto
    width=windows.get(s,1000)
    w=min(LIBRARY,width-PAGE_RESERVE) if s in libraries else widths.get(s,240)
    dark=s.startswith(("Dark","Night"))
    drag_scene=s in drags or group in ("Drag a tab","Drop on a tile or space")
    empty=s.startswith("Empty") and s!="EmptyHistory" or s in ("Created","NightCreated","Unbound")
    history=group=="Retry history deletion"
    progress=dict(Early=.35,Late=.65,Reverse=.17).get(s,int(s in ("Last","Pull","Ready","Rebound")))
    labels=["Harbour","Reef","Canopy","Inlet"][:4 if s=="Four" else 3 if s=="Three" else 2 if s in panes else 1]
    focus=int(s in ("Right","Grip","Frozen","Resized","NewPane"))
    if s=="NewPane":
        labels[1]="New Tab"
    if progress>=.5:
        labels[0]="Canopy"
    if s=="Restored":
        labels[0]="Wind map"
    if s in ("Recovered","LakeRestored"):
        labels[0]="Forecast"
    if s=="Moved":
        labels[0]="Weather report"
    host="" if empty or s=="NewPane" else "⚙ chrome://history" if history else {"Harbour":"tide.test","Reef":"reef.test","Canopy":"oak.test","Wind map":"wind.test","Weather report":"weather.test","Forecast":"weather.test"}[labels[focus]]
    bg=DARK if dark else LOOK
    if progress:
        bg=f"color-mix(in srgb,{LOOK},#dae2cc {progress*100}%)"
    theme=appearance(dark)+f"--panel:{bg};background:var(--panel);"
    theme+=f"--menu:{MENUS[dark]};"+("--drag:#ffffff38;--ink:#8fd3d7;" if dark else "--drag:#00000038;")
    return width,theme

def fullscreen_hint(position=""):
    if s not in ("Full","Page"):
        return ""
    return box("To exit full screen, press and hold Esc",position+"padding:14px 22px;background:#212529ed;color:white;border-radius:22px",name="Hold Esc")

def render():
    global locked
    width,theme=prepare()
    if s.startswith("Profile"):
        body=profiles()
    else:
        inset=0 if s=="Page" else PAGE
        floating=s in floats or s in hidden
        body="" if floating else panel()
        body+=box(page_area(),f"padding:{inset}px {inset}px {inset}px {inset if floating else 0}px;flex:1;min-width:0")
        if s in floats:
            body+=panel()
        if s=="Start":
            bar=box("Ararat　 File　 Edit　 View","font-weight:550")+action("Spaces","Spaces",center+"width:70px;height:24px",Start="Spaces")+" Tabs　 Archive　 Window　 Help"
            body+=box(bar,"position:absolute;top:0;left:240px;right:0;height:24px;background:#f4f5f6;color:#222;align-items:center;padding-left:12px;gap:8px;font-size:13px")
        body+=fullscreen_hint("position:absolute;top:34px;left:355px;pointer-events:none;")
        if s=="DeleteError":
            body+=box("Archive unchanged. Couldn’t save the changes.","position:absolute;left:505px;bottom:32px;padding:14px 20px;border-radius:12px;background:#25282b;color:white")
        if s in tips:
            body+=tooltip()
        if s in drags:
            body+=drag()
        if s=="Rename":
            body+='<script>document.addEventListener("keydown",event=>{if(event.key==="Escape" && location.hash==="#Rename") location.hash="Rows"})</script>'
        body+=gestures()
    locked=False
    if state in menus:
        body+=menu()
    if state in auto:
        body+=control("(by itself)",auto[state],"","position:absolute;inset:0;z-index:5")
    window=box(body,theme+f"position:relative;width:{width}px;height:700px;overflow:hidden;background:var(--panel);font-size:14px","proto")
    return box(window,"width:1000px;height:700px;background:#e8eded;justify-content:center")

groups={key:name for name,grid in flows for line in grid for key in line if key}
for state,group in groups.items():
    links=[]
    title=titles.get(state,re.sub("([a-z])([A-Z])",r"\1 \2",state))
    m.screen(state,title,render(),links)

for spec in Path(__file__).resolve().parents[1].glob("spec*.md"):
    content=spec.read_text()
    starts=set(re.findall(r"\[mock\]\(mock/index.html#(\w+)\)",content))
    assert entries<=starts<=set(m.screens),(spec,entries-starts,starts-set(m.screens))
    for decision in re.findall(r"^\| SQ-\d+ \| ([^|]+)",content,re.M):
        links=re.findall(r"\[([^\]]+)\]\(mock/index.html#(\w+)\)",decision)
        assert links,(spec,decision)
        for label,key in links:
            assert groups[key]+" › "+m.screens[key][0]==label,(spec,key)
seen=set(entries)
for _ in m.screens:
    seen.update(t[1][1:] for k in list(seen) for t in m.screens[k][2] if t[1])
assert seen==set(m.screens),set(m.screens)-seen
for menu_id,source in menus.items():
    assert {k for k,(_,_,items) in m.screens.items() if any(t[1]=="#"+menu_id and len(t)==2 for t in items)}=={source},menu_id
tokens={key:list(items) for key,items in TOKENS.items()}
tokens["color"] += [("Focus ring",RING,"Keyboard focus"),("Coast",LOOK,"Sample Look on docked and floating panels"),
                    ("Create",PRIMARY,"CreateSpaceView.primaryFill"),
                    ("Create error",CREATE_ERROR,"Space creation error sample"),
                    ("Warning",WARNING,"History warning icon sample"),
                    ("Warning dark",DARK_WARNING,"Dark warning background sample"),
                    ("Menu selection",MENU_SELECTION,"Selected command sample"),
                    ("Restore",RESTORE,"Restore button sample"),("Delete",DELETE,"Destructive action sample"),
                    ("Menu light",MENUS[0],"Light menu sample"),("Menu dark",MENUS[1],"Dark menu sample")]
tokens["type"] += [("Create heading",f"{metric('createSpaceHeadingSize'):g} pt semibold"),
                   ("Create caption",f"{metric('createSpaceCaptionSize'):g} pt regular"),
                   ("Archive URL",f"{metric('archiveURLSize'):g} pt regular")]
tokens["spacing"] += [(metric(key),use) for key,use in [
    ("floatingInset","Floating inset"),("cardInset","Page inset"),("createSpaceInset","Create inset"),
    ("createSpaceGap","Create gap"),("createSpaceFieldHeight","Name height"),("createSpaceProfileHeight","Profile height"),
    ("createSpaceButtonHeight","Create height"),("archiveRailContentWidth","Rail content"),("archiveRailDividerWidth","Rail divider"),
    ("archiveListWidth","Archive list"),("archiveRowPitch","Archive pitch"),("archiveSearchHeight","Search height"),
    ("libraryContentInset","Footer to dock"),("libraryButtonBottom","Library bottom"),("libraryButtonSize","Library button")]]
tokens["spacing"] += [(RAIL_TILE_WIDTH,"Library tile width"),(RAIL_TILE_HEIGHT,"Library tile height")]
tokens["radius"] += [(CREATE_RADIUS,"Create button (sample)"),(R,"Floating panel"),(metric("createSpaceCardRadius"),"Create card"),(metric("archiveRowRadius"),"Archive entry")]
m.question("SQ-1", "When should the hold-Esc hint appear?", screens=["Full", "FullEdge"], decision="Show it on entry to browser or page fullscreen. Skip it when revealing the sidebar at the edge.")
m.question("SQ-2", "Which Look should the floating sidebar use?", screens=["Floating", "NightFloat"], decision="Match the docked sidebar’s Look.")
m.question("SQ-3", "Where does the 12 pt gap below the Library footer button go?", screens=["Archive", "SmallLibrary"], decision="Leave 12 pt between the button and the dock. The dock takes the remaining 41 pt.")

m.set_tokens(intro="SidebarMetrics, LibraryView and CreateSpaceView supply dimensions and colour. Shared tokens check Swift against mock-values.json. Looks and menus are samples.",**tokens)

def sheet(title, intro, states, draw, height):
    global state,locked,group
    cells=""
    for state in states.split():
        group=groups[state]
        width,theme=prepare()
        locked=True
        body,style=draw(width)
        sample=box(body,theme+"position:relative;"+style,"proto",title)
        cells+=box(box(m.screens[state][0],"font-size:13px;font-weight:500")+sample,column+"gap:8px")
    heading=box(title,"font-size:24px;font-weight:650")+box(intro,"max-width:76ch;font-size:15px;line-height:1.45")
    root=box(heading+box(cells,"flex-wrap:wrap;align-items:start;gap:24px"),column+f"gap:16px;padding:16px;width:{m.pw}px;box-sizing:border-box;font-family:{FONT};color:#182a2e")
    m.sheet("Parts-"+title.replace(" ","-"),title,root,height)

def rail_sample(width):
    floating=s in floats
    body=panel()+(drag(True) if s in drags else "")
    sample_width=305 if s in drags else w+2*INSET if floating else w
    return body,f"width:{sample_width}px;height:700px;"+("background:white;overflow:hidden" if floating else "")

sheet("Window header","The lights lose colour on deactivation. The field follows the focused page. More stays at the trailing edge.",
      "Minimum Default Docked Wide Inactive Empty FullEdge Right",lambda width:(header(host),column+f"width:{w}px"),600)
sheet("Edge reveal","A floating panel sits 5 pt inside three edges. Reduced motion skips travel. An empty selection keeps the panel visible.",
      "Showing Floating Held Hiding Instant NightFloat EmptyFloat FullEdge",rail_sample,1700)
sheet("Space paging","Only the list and tiles travel. The dock blends selection. Pull past the last space to fill the ring and release to create.",
      "First Early Late Reverse Last Pull Ready ExitPull",rail_sample,1700)
sheet("Create space","A blank name disables Create Space. During submission both buttons lock. After 250 ms the primary label changes. Failure keeps the name.",
      "Blank Named HoverCreate PressCreate KeyCreate Creating Failed Retry NightBlank NightName",
      lambda width:(form(),column+f"width:{w}px;height:450px"),1700)
sheet("Drag target","The copy omits row actions. The insertion line steps by 16 pt per level above the copy. A different profile dims its dock cell.",
      "Press Copy Root Inside Deep Outdent FolderTarget Expanded Scroll Scrolled Slot ToSpace Refused Returning DarkLine DarkFolder DarkSlot",rail_sample,4700)
sheet("Page drop","A half-page target previews the split. The drag copy stays above the target until release.",
      "Half",lambda width:(page_area()+drag(True),"width:1000px;height:700px;padding:10px 10px 10px 240px"),930)
sheet("Split segments","Equal segments share one row. Focus selects a segment and the corresponding pane. A transfer preserves the row.",
      "Pair Right Vertical Three Four Remote Missing NewPane",lambda width:(segments(),column+f"width:{w}px;padding:8px 0"),440)
sheet("Page frames","The 10 pt divider moves before the page resizes. A 2 pt ring follows focus. The inactive window keeps a snapshot when available.",
      "Pair Right Grip Frozen Resized Vertical Three Four Remote Missing NewPane",
      lambda width:(page_area(),f"width:{width-w-PAGE}px;height:680px"),8600)
sheet("Fullscreen hint","The engine shows the hint once on entry. Leaving the edge overlay keeps the same page frame without repeating the hint.",
      "Full Page FullReading",lambda width:(fullscreen_hint(),center+"width:360px;height:90px"),310)
sheet("Empty selection","Only bound shortcuts appear. Fullscreen preserves the empty selection.",
      "Empty Unbound EmptyFull",lambda width:(page_area(),"width:352px;height:160px"),380)
sheet("Context menus","Disabled commands keep their place. Move to opens a submenu. Each sample shows one menu at its intrinsic height.",
      "TodayMenu Move PinMenu Disabled FavMenu FolderMenu SpaceMenu BlankMenu PaneMenu Plus Spaces DarkMenu DarkFolderMenu NightPlus",
      lambda width:(menu(True),"padding:4px"),1550)
sheet("Confirmation","Cancel leaves the original rows intact. The destination picker lists eligible profiles for a retired source.",
      "DeleteFolder DeleteMany ClearAll ChooseProfile ProfileList LakeChoice",lambda width:(menu(True),"padding:8px"),850)
sheet("Shortcut tips","Capsules grow with the label and bound keys. Held keys change fill. Menu tracking and rename suppress the entire tip.",
      " ".join(tips),lambda width:(tooltip(True),center+"width:252px;height:60px"),720)
sheet("Archive","The rail keeps 112 pt plus a divider. The list yields below 667 pt. The footer clears the 41 pt dock by 12 pt.",
      "Archive SmallLibrary FloatArchive DarkArchive Results NoMatch HoverRow FocusRow Multi Retired ErrorRow Cleared",rail_sample,4700)
sheet("History warning","One warning per affected window stays visible during retry. Dismissal hides current failures. A new failure can show it again.",
      "Failure Retrying DarkFailure NewFailure",lambda width:(banner(),column+"width:240px;padding-top:8px"),410)

m.build(flows,__file__)
