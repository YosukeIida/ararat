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

def color(key):
    channels = next(v["expected"] for v in values if v["swift"] == key)
    return "#" + "".join(f"{round(c * 255):02x}" for c in channels[:3])

TEAL = color("SpaceAccent.teal")
DARK = color("SidebarPanelView.defaultDarkBackground")
FONT = "-apple-system,BlinkMacSystemFont,'SF Pro Text',system-ui,sans-serif"
R = metric("cornerRadius")
TILE = 47
GAP = 8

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
.proto{font-size:14px;line-height:1.2;white-space:normal}
.proto svg{display:block}
.proto .text{min-width:0;white-space:nowrap;text-overflow:ellipsis;overflow:hidden;flex:1}
.proto a.hot:not([data-kind="tile"]):hover{filter:brightness(.92);box-shadow:inset 0 0 0 1px currentColor}
.proto a.hot:not([aria-label="Dismiss"]):not([aria-label="(by itself)"]):before{content:"";position:absolute;left:50%;top:50%;transform:translate(-50%,-50%);min-width:44px;min-height:44px;width:100%;height:100%;z-index:-1}
.proto a.hot{isolation:isolate}
.proto a.hot[data-kind="action"]:hover{background:var(--over)}
.proto a.hot[data-kind="option"]:hover{background:#2f6f73;color:white}
"""
m = Mock("command-overlay", "Ararat command bar", dict(canvas="#f1f3f3", fg="#182a2e", muted="#495d61",
         accent=TEAL, border="#c4cecf"), FONT, CSS, "2026-12-13T14:08:00Z", size=(1040, 700))

def box(content="", style="", cls=""):
    return f'<div class="{cls}" style="display:flex;{style}">{content}</div>'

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
    return f'<svg aria-hidden="true" width="{size}" height="{size}" viewBox="0 0 24 24"><path d="{paths[name]}" stroke="currentColor" stroke-width="{weight}" fill="none" stroke-linecap="round" stroke-linejoin="round"/></svg>'

center = "align-items:center;justify-content:center;"
column = "flex-direction:column;"
def badge(i):
    bg = ["#326c70", "#9c563c", "#476441", "#495a91", "#805077"][i % 5]
    return box(icon(["Peak","Wave","Leaf","Book","Sun"][i % 5], 14), center+f"background:{bg};color:white;width:16px;height:16px;border-radius:5px")

def at(x,y,w,h):
    return f"position:absolute;left:{x}px;top:{y}px;width:{w}px;height:{h}px;"

def control(label, target, body="", style="", back=False, reason="Unchanged window control (A or B)", cls="action"):
    if locked:
        return box(body,style)
    if not target:
        links.append((label,None,reason))
        return box(body,style)
    assert target != state
    links.append((label,"#"+target,"back") if back else (label,"#"+target))
    return f'<a class="hot" href="#{target}" aria-label="{escape(label)}" data-kind="{cls}" style="display:flex;{style}">{body}</a>'

flows = [
 ('Open a page', [
    ['Home', 'Recent', 'Query', 'SearchResults', 'DarkReef'],
    ['DarkHome', 'DarkRecent', 'DarkMiss', 'DarkResults', 'DarkPin'],
    ['Solo', 'NoRecent', 'Hover', 'Reef', 'BackToSearch'],
    [None, None, 'DepthResults', 'TideResults'],
    [None, 'Suggested', 'Arrow', 'Refreshed', 'Almanac'],
    [None, 'Preparing', 'Queued', 'SuggestedResult', 'Duplicate'],
    [None, 'Edit', 'ClearedEdit', 'Address', 'NewAddress'],
    [None, None, 'Miss', 'MissResults', 'NewToday'],
    [None, 'SearchOnly', 'Terms', 'Unavailable', 'ResultsHere'],
 ]),
 ('Run a command',
  [['SettingsQuery', 'Settings'],
   ['Travel', 'Range'],
   [None, 'OpenedFolder'],
   [None, 'MovedSpace'],
   [None, 'MovedFolder'],
   ['Translate', 'Translated'],
   ['Offer', 'Password'],
   ['Restore', 'Restored']]),
 ('Find on a page',
  [['Read', 'Find', 'First', 'Pending', 'Count', 'Next', 'Last'],
   [None, None, 'Single', None, 'Previous', 'Pressed', None],
   [None, None, 'Zero', None, 'Focus', None, None]]),
 ('Recover a page',
  [['Offline', 'Retry', 'Loaded'],
   ['DNS', 'Again', None],
   ['Crash', 'Reloading', 'Recovered'],
   [None, 'Archived', None],
   ['PinCrash', 'PinLoading', 'PinBack'],
   [None, 'Unloaded', None],
   ['Certificate', 'Advanced', None],
   ['Refused', 'NativeRetry', None]]),
 ('Open in a space', [
    ['Little', 'Spaces', 'Filter', 'SentRange'],
    ['Chevron', 'ChevronMenu', 'ChevronFilter'],
    [None, 'Profiles', 'Switched'],
    ['OpenHover', 'OpenPress', 'Sent'],
    ['OpenFocus', 'LittleCopy', 'LittleClosed'],
    ['Blank', 'BlankEdit', 'BlankURL'],
    ['Keep', 'Kept', 'Extensions'],
    ['Refusal', 'Stayed'],
    [None, 'LittleEdit', 'LittleURL', 'LittlePage'],
 ]),
 ('Update', [['Ready']]),
 ('Present a page',
  [['Presenter', 'Popup', 'Orphan', 'Nested', 'Parent'],
   [None, None, 'PopupClosed', None, None],
   ['PrivatePresenter', 'PrivatePopup', 'Detached', 'Gone', None]]),
 ('Browse privately',
  [['PrivateStart', 'PrivateEdit', 'PrivateTyped', 'Private', 'PrivateBar', 'PrivateQuery', 'PrivateSearch'],
   [None, None, None, None, None, 'PrivateAddress', 'TwoPrivate'],
   ['NoSelection', 'Chosen', None, None, None, None],
   ['CurrentCrash', 'PrivateReload', None, None, None, None],
   ['PrivateCrash', None, None, 'Closed'],
   [None, None, None, 'ClearedPrivate']]),
 ('Switch tabs',
  [['Hold', 'Switcher', 'Second', 'BlankTab'],
   ['Quick', 'SwitchedTab', 'Third', 'SwitchPin'],
   [None, 'Cancelled', None, None]]),
 ('Undo a batch',
  [['Before', 'Clear', 'Replace', 'EditMenu', 'Undone'],
   [None, None, 'UndoFocus', None, None],
   [None, None, 'UndoHover', 'UndoPress', None],
   [None, None, 'Expired', None, None],
   ['Below', 'BelowMenu', 'Batch', 'BatchExpired', None],
   [None, 'BatchProposal', 'BatchCopy', 'BatchMenu', 'Returned'],
   ['Copy', 'Copied', 'Faded', None, None]]),
 ('Retry history deletion', [['Failure', 'Retrying', 'Deleted'], ['FailedAgain', 'Dismissed', None]]),
]

titles = {'Home': 'Reading',
 'MissResults': 'Results for qxvz',
 'Recent': 'Recent tabs',
 'Query': 'Search and tabs',
 'SearchResults': 'Search results',
 'DarkHome': 'Reading · dark',
 'DarkPin': 'Harbour log · dark',
 'DarkReef': 'Reef survey · dark',
 'Solo': 'One tab',
 'Hover': 'Pointer over Reef',
 'BackToSearch': 'First row after refresh',
 'Reef': 'Existing tab',
 'Arrow': 'Keyboard selection',
 'Refreshed': 'History arrives',
 'Almanac': 'History page',
 'Miss': 'Only the typed row',
 'Edit': 'Selected address',
 'Address': 'Open URL',
 'NewAddress': 'Same tab',
 'ClearedEdit': 'Cleared address',
 'Preparing': 'Waiting for index',
 'Queued': 'Return queued',
 'NoRecent': 'No other tabs',
 'NewToday': 'New Today tab',
 'Duplicate': 'Current address in a new tab',
 'SearchOnly': 'Search only',
 'Terms': 'Search terms',
 'Unavailable': 'Search engine unavailable',
 'ResultsHere': 'Search in place',
 'DarkRecent': 'Recent tabs · dark',
 'DarkMiss': 'No other results · dark',
 'DarkResults': 'Results · dark',
 'Suggested': 'Provider suggestions',
 'SuggestedResult': 'Suggested search',
 'DepthResults': 'Search for reef depth',
 'TideResults': 'Search for reef tides',
 'SettingsQuery': 'Promoted command',
 'Settings': 'Space settings',
 'Travel': 'Space and folder rows',
 'Range': 'Another space',
 'OpenedFolder': 'Expanded folder',
 'MovedSpace': 'Moved out of Coast',
 'MovedFolder': 'Moved into folder',
 'Translate': 'Translate page',
 'Translated': 'Translated page',
 'Offer': 'Save password',
 'Password': 'Password offer',
 'Restore': 'Reopen closed tab',
 'Restored': 'Reopened page',
 'Read': 'Article',
 'Find': 'Empty field',
 'First': 'First request',
 'Pending': 'Still searching',
 'Count': 'First match',
 'Next': 'Next match',
 'Last': 'Last match',
 'Single': 'One match',
 'Previous': 'Previous hovered',
 'Pressed': 'Next pressed',
 'Zero': 'Not found',
 'Focus': 'Close focused',
 'Offline': 'Offline',
 'Retry': 'Loading again',
 'Loaded': 'Back online',
 'DNS': 'Name not resolved',
 'Again': 'Lookup fails again',
 'Crash': 'Today crash',
 'Reloading': 'Reloading Today',
 'Recovered': 'Today restored',
 'Archived': 'Today archived',
 'PinCrash': 'Pinned crash',
 'PinLoading': 'Reloading pin',
 'PinBack': 'Pin restored',
 'Unloaded': 'Pin closed',
 'Certificate': 'Certificate warning',
 'Advanced': 'Certificate details',
 'Refused': 'Connection refused',
 'NativeRetry': 'Retrying connection',
 'Little': 'Little Window',
 'Spaces': 'Space menu',
 'Filter': 'Matching space',
 'SentRange': 'In Range',
 'Profiles': 'Profile menu',
 'Switched': 'New profile',
 'LittleEdit': 'Edit URL',
 'LittleURL': 'Typed address',
 'LittlePage': 'New page',
 'LittleCopy': 'Link copied',
 'Extensions': 'Extension actions',
 'OpenHover': 'Open hovered',
 'OpenPress': 'Open pressed',
 'Sent': 'In Coast',
 'OpenFocus': 'Open focused',
 'Chevron': 'Menu button hovered',
 'ChevronMenu': 'Space choices after hover',
 'ChevronFilter': 'Filtered choices after hover',
 'Blank': 'No address',
 'BlankEdit': 'Empty editor',
 'BlankURL': 'First address',
 'Refusal': 'Destination unavailable',
 'Stayed': 'Handoff refused',
 'Keep': 'Close after opening off',
 'Kept': 'Page moved',
 'LittleClosed': 'Archived on close',
 'Presenter': 'Open a presenter',
 'Popup': 'Page popup',
 'Orphan': 'Opener closed',
 'Nested': 'Nested popup',
 'Parent': 'Presenter remains',
 'PopupClosed': 'Popup closed',
 'PrivatePresenter': 'Private presentation',
 'PrivatePopup': 'Private popup',
 'Detached': 'Private opener closed',
 'Gone': 'Private popup closed',
 'PrivateStart': 'Fresh private window',
 'PrivateEdit': 'Private field cleared',
 'PrivateTyped': 'First private address',
 'Private': 'A private page',
 'PrivateBar': 'Private New Tab',
 'PrivateQuery': 'Private results',
 'TwoPrivate': 'Two private tabs',
 'PrivateAddress': 'Private URL',
 'PrivateSearch': 'Private search results',
 'NoSelection': 'Three unselected tabs',
 'Chosen': 'Selected private tab',
 'CurrentCrash': 'Private crash · previous label',
 'PrivateReload': 'Reloading privately',
 'PrivateCrash': 'Private crash · approved label',
 'Closed': 'Last tab closed',
 'ClearedPrivate': 'Cleared without Undo',
 'Hold': 'Hold Control',
 'Third': 'Pinned alternative',
 'SwitchPin': 'Pinned tab',
 'BatchExpired': 'Archive Undo expired',
 'Switcher': 'Recent alternatives',
 'Second': 'Next alternative',
 'BlankTab': 'Blank page',
 'Quick': 'Release early',
 'SwitchedTab': 'Previous tab',
 'Cancelled': 'Cancelled',
 'Before': 'Clear Today',
 'Clear': 'Tabs cleared',
 'UndoHover': 'Undo hovered',
 'UndoPress': 'Undo pressed',
 'Undone': 'Order restored',
 'UndoFocus': 'Undo focused',
 'Replace': 'Link copied instead',
 'EditMenu': 'Edit within five seconds',
 'Expired': 'Five seconds elapsed',
 'Below': 'Archive below',
 'BelowMenu': 'Today row menu',
 'Batch': 'Tabs archived · previous announcement',
 'BatchProposal': 'Tabs archived · approved announcement',
 'BatchCopy': 'Replacement toast',
 'BatchMenu': 'Undo Archive Tabs',
 'Returned': 'Rows restored',
 'Copy': 'Copy a link',
 'Copied': 'Link copied',
 'Faded': 'Two seconds elapsed',
 'Failure': 'Partial deletion',
 'Retrying': 'Try Again',
 'Deleted': 'Warning cleared',
 'FailedAgain': 'Retry failed',
 'Dismissed': 'Warning dismissed',
 'Ready': 'Restart to Update'}


paths.update({
    "Lock":"M5 10h14v11H5zM8 10V7a4 4 0 0 1 8 0v3",
    "Mask":"M2 6l10 3 10-3v6q-1 10-10 3Q3 22 2 12zM6 12l2 1m8 0 2-1",
    "Tick":"M4 12l5 5L20 6","Up":"M5 15l7-7 7 7",
    "Search":"M17 17l5 5M2 10a8 8 0 1 0 16 0 8 8 0 1 0-16 0",
    "Info":"M2 12a10 10 0 1 0 20 0 10 10 0 1 0-20 0M12 7v.2M12 11v6",
    "History":"M2 12a10 10 0 1 0 20 0 10 10 0 1 0-20 0M12 6v6l4 2",
    "Grid":"M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z",
    "Key":"M10 14a6 6 0 1 1 3 3L6 24H1v-5zM16 8h.1",
    "Sad":"M2 4h20v16H2zM2 8h20M8 12h.1M16 12h.1M9 17q3-4 6 0",
    "Offline":"M2 3l20 19M2 9l3-2M9 6q7-2 13 3M5 13l4-2M15 11l4 2M8 17q4-4 8 0M12 20h.1",
    "Command":"M8 8H5a3 3 0 1 1 3-3v14a3 3 0 1 1-3-3h14a3 3 0 1 1-3 3V5a3 3 0 1 1 3 3z",
    "Puzzle":"M3 4h6a3 3 0 1 1 6 0h5v6a3 3 0 1 1 0 6v5H3v-6a3 3 0 1 0 0-6z",
})
for file,group in [("CommandBarController","CommandBarMetrics"),("LittleWindowBar","LittleWindowMetrics")]:
    source=(UI/(file+".swift")).read_text()
    for entry in values:
        if entry["swift"].startswith(group+".") and isinstance(entry["expected"],(int,float)):
            field=entry["swift"].split(".")[1]
            assert float(re.search(r"let "+field+r": CGFloat = ([\d.]+)",source)[1])==entry["expected"]

shadow="box-shadow:0 12px 38px #1114,0 2px 6px #1112;"
floating="position:absolute;z-index:6;background:var(--menu);border-radius:12px;"+shadow
mid="align-items:center;"
square=center+"width:28px;height:28px;border-radius:8px;"
full="position:absolute;inset:0;"
graphite=color("SpaceAccent.privateColor")
little_states=set("Little LittlePage Blank Switched Refusal Stayed Keep Kept OpenHover OpenPress OpenFocus Chevron LittleCopy".split())
popups=set("Popup Orphan Nested Parent PrivatePopup Detached".split())
private_states=set("PrivateStart Private PrivateSearch TwoPrivate NoSelection Chosen CurrentCrash PrivateCrash PrivateReload PrivatePresenter PrivatePopup Detached".split())
find_states=set("Find First Pending Count Next Last Single Zero Previous Pressed Focus".split())
crashes=set("Crash PinCrash PrivateCrash CurrentCrash".split())
batch=set("Batch BatchCopy BatchProposal".split())
cleared=set("Clear UndoHover UndoPress UndoFocus Replace Expired".split())
automatic=dict(First="Pending",Pending="Count",Pressed="Next",Retry="Loaded",Reloading="Recovered",PinLoading="PinBack",
    PrivateReload="Private",NativeRetry="Loaded",Retrying="Deleted",Copied="Faded",LittleCopy="Little",Quick="SwitchedTab",
    Hold="Switcher",Queued="SearchResults",Arrow="Refreshed")
menus=dict(ChevronMenu="Chevron",ChevronFilter="Chevron",BelowMenu="Below",Spaces="Little",Filter="Little",Profiles="Little",Extensions="Little",EditMenu="Replace",BatchMenu="BatchCopy",
    Switcher="Hold",Second="Hold",Third="Hold",Settings="Home",Password="Home")
reef=("Reef survey","Switch to Tab","Reef")
recent=[("Reef survey","Today","Reef"),("Harbour log","Pinned","Before")]
search=("reef","Search","SearchResults")
history=("Reef almanac","History","Almanac")
url="https://coast.test/inlet"
new="https://buoy.test"
panels={
    "Recent":("Home","","Query",recent),
    "Query":("Home","reef","Miss",[search,reef]),
    "BackToSearch":("Home","reef","Miss",[search,reef,history]),
    "Hover":("Home","reef","Miss",[search,reef,history]),
    "Arrow":("Home","reef.test/survey",None,[search,reef]),
    "Refreshed":("Home","reef.test/survey","Miss",[search,reef,history]),
    "Miss":("Home","qxvz","Query",[("qxvz","Search","MissResults")]),
    "Preparing":("Home","reef",None,[]),"Queued":("Home","reef",None,[]),
    "NoRecent":("Solo","",None,[]),
    "DarkRecent":("DarkHome","","DarkMiss",[("Reef survey","Today","DarkReef"),("Harbour log","Pinned","DarkPin")]),
    "DarkMiss":("DarkHome","qxvz","DarkRecent",[("qxvz","Search","DarkResults")]),
    "Edit":("Home",url,"ClearedEdit",[(url,"Open URL","Home")]),
    "ClearedEdit":("Home","","Address",recent),
    "Address":("Home",new,"ClearedEdit",[(new,"Open URL","NewAddress")]),
    "SearchOnly":("Home","","Terms",[]),
    "Terms":("Home","reef","SearchOnly",[("reef","Search","Unavailable")]),
    "Unavailable":("Home","reef","SearchOnly",[("reef","Search","ResultsHere")]),
    "Suggested":("Home","reef",None,[search,reef,history]+[("reef "+q,"Search suggestion",dest) for q,dest in [("map","SuggestedResult"),("depth","DepthResults"),("tides","TideResults")]]),
    "SettingsQuery":("Home","set",None,[("set","Search",None),("Settings…","⌘,","Settings")]),
    "Travel":("Home","range",None,[("range","Search",None),("Go to Range notes","Open Folder","OpenedFolder"),
        ("Move Tab to Range notes","Move Tab","MovedFolder"),("Switch to Range","Switch to Space","Range"),("Move Tab to Range","Move Tab","MovedSpace")]),
    "Translate":("Home","translate",None,[("translate","Search",None),("Translate Page","","Translated")]),
    "Offer":("Home","save password",None,[("save password","Search",None),("Save Password…","","Password")]),
    "Restore":("Home","reopen",None,[("reopen","Search",None),("Reopen Closed Tab","⇧⌘T","Restored")]),
    "LittleEdit":("Little",url,"LittleURL",[(url,"Open URL","Little")]),
    "LittleURL":("Little",new,"LittleEdit",[(new,"Open URL","LittlePage")]),
    "BlankEdit":("Blank","","BlankURL",[]),"BlankURL":("Blank",url,"BlankEdit",[(url,"Open URL","Little")]),
    "PrivateEdit":("PrivateStart","","PrivateTyped",[]),
    "PrivateTyped":("PrivateStart",url,"PrivateEdit",[(url,"Open URL","Private")]),
    "PrivateBar":("Private","","PrivateQuery",[]),
    "PrivateQuery":("Private","reef","PrivateAddress",[("reef","Search","PrivateSearch")]),
    "PrivateAddress":("Private","buoy.test","PrivateQuery",[("buoy.test","Open URL","TwoPrivate")]),
}
openers={**menus,**{key:v[0] for key,v in panels.items()}}
def lights(target=None):
    return box("".join(control(name,dest,"",f"background:{c};width:14px;height:14px;border-radius:50%;border:1px solid #0001")
        for name,c,dest in [("Close window","#fe6058",target),("Minimize","#ffbe30",None),("Enter fullscreen","#29c842",None)]),
        mid+"gap:9px;width:80px;height:46px;padding-left:12px")

def button(label,dest,primary=False,back=False,reason="Outside the example"):
    return control(label,dest,label,center+"border-radius:7px;font-weight:500;font-size:13px;padding:0 15px;height:30px;"+
        ("background:var(--accent);color:white" if primary else "background:var(--tile);border:1px solid #8884"),back,reason)

def hints(items):
    return box("".join(control(label,dest,label,center+"background:rgba(20,20,24,.62);color:white;border-radius:6px;font-size:12px;padding:4px 10px",
        label.startswith("Esc"),"Key has no separate outcome in this example") for label,dest in items),center+"gap:20px;margin-top:16px")

def panel():
    owner,query,edit,rows=panels[state]
    small=owner in little_states
    editing=small or state in ("Edit","Address","ClearedEdit","PrivateEdit","PrivateTyped")
    focus=state in ("SearchOnly","Terms","Unavailable")
    placeholder="Edit URL or search…" if editing else "Search…" if focus else "Search or enter URL…"
    chosen=1 if state in ("Arrow","Refreshed") else 0
    selection="background:#75b7ff80;" if state in ("Edit","LittleEdit") else ""
    input_text=box(escape(query or placeholder),selection+("color:var(--quiet)" if not query else ""))
    field=control("Type or clear query",edit,icon("Info" if editing else "Search",22)+input_text,
        mid+"padding:0 22px;gap:14px;height:60px;font-size:22px;"+("padding-bottom:16px" if state=="Unavailable" else ""),reason="Fixed sample query")
    if state=="Unavailable":
        field+=box("Search engine unavailable.",at(22,40,340,16)+"font-size:12px;color:var(--quiet)")
    body=""
    for i,(name,detail,dest) in enumerate(rows):
        active=i==chosen
        symbol={"Open URL":"Globe","Search":"Search","Search suggestion":"Search","History":"History","Switch to Space":"Grid",
            "Open Folder":"Folder","Move Tab":"Folder" if "notes" in name else "Grid"}.get(detail,"Key" if name.startswith("Save") else "Command")
        tab=detail in ("Today","Pinned","Switch to Tab")
        glyph=badge(1 if name=="Reef survey" else 2) if tab else icon(symbol)
        tail=(" — "+("reef.test/survey" if name=="Reef survey" else "harbour.test")) if tab else ""
        fill="background:var(--accent);color:white;" if active else "background:var(--tile);" if state=="Hover" and i==1 else ""
        line=box(glyph,center+"width:26px;height:26px;background:var(--tile);border-radius:6px")
        line+=box("<b>"+escape(name)+"</b>"+text(tail,"font-weight:400"),mid+"gap:4px;flex:1;min-width:0;font-size:15px")
        line+=box(detail,mid+"font-weight:500;font-size:14px")+(box("→",center+"width:22px;height:22px;border-radius:6px;background:#8883") if tab else "")
        if detail=="Search suggestion" and i==3:
            fill+="box-shadow:0 -1px #8884;"
        body+=control(name+" · "+detail,dest,line,mid+"height:50px;gap:14px;padding:0 14px;border-radius:10px;"+fill,
                      reason="Other search terms use the same path as reef",cls="result")
    if body:
        field+=box(body,column+"padding:10px;gap:2px;box-shadow:0 -1px #8883")
    if private:
        field+=box("Nothing is added to history in a private window.",center+"height:32px;font-size:12px;color:var(--quiet)")
    card=box(field,column+shadow+"position:relative;border-radius:14px;outline:2px solid #8883;background:var(--glass);backdrop-filter:blur(30px)")
    if small:
        card=box(card,column+"--quiet:#cbcbd1;--glass:#18181bf5;--tile:#ffffff24;color:#ebebeb")
    if not small:
        dest=rows[chosen][2] if rows else "Queued" if state=="Preparing" else None
        arrow={"Query":"Arrow","Hover":"Refreshed","Refreshed":"BackToSearch","BackToSearch":"Refreshed"}.get(state)
        force={"Edit":"Duplicate","ClearedEdit":"Reef","Address":"NewToday","Terms":"Unavailable","Unavailable":"SearchResults"}.get(state,dest if not editing else None)
        card+=hints([("↑ ↓ Select",arrow),("↩ Open",dest),("⌘↩ Open in new tab",force),("Esc Close",owner)])
    return box(card,column+("position:absolute;top:80px;left:68px;width:504px;" if small else "position:absolute;top:180px;left:252px;width:766px;")+"z-index:7;")

pin="Harbour log"
inlet="North Inlet"
survey="Reef survey"
blank="New Tab"
hosts={"North Inlet · new tab":"coast.test",inlet:"coast.test",pin:"harbour.test",survey:"reef.test",blank:"","Buoy map":"buoy.test","Reef almanac":"tides.test",
       "Field guide":"guide.test","Drift atlas":"drift.test","Tide watch":"watch.test","Launch deck":"slides.test"}
def workspace():
    selected=inlet
    today=[inlet,survey]
    if s in ("Solo","Private","CurrentCrash","PrivateCrash","PrivateReload"):
        today=[inlet]
    if s in ("Reef","DarkReef","SwitchedTab","Archived","Unloaded","MovedSpace"):
        selected=survey
    if s in ("Archived","MovedSpace","MovedFolder"):
        today=[survey]
    if s in ("DarkPin","Unloaded","PinCrash","PinBack","PinLoading","Before","Undone","Below","Returned") or s in cleared|batch:
        today=[] if s in cleared else [inlet] if s in batch else today
        if s!="Unloaded":
            selected=pin
    if s=="BatchExpired":
        today=[inlet]
    if s in ("Below","Returned") or s in batch:
        selected=inlet
    if s=="SwitchPin":
        selected=pin
    if s in ("SwitchPin","SwitchedTab","BlankTab","Cancelled","Quick","Hold"):
        today.append(blank)
        if s=="BlankTab":
            selected=blank
    if s=="Duplicate":
        selected="North Inlet · new tab"
        today=[inlet,survey,selected]
    if s in ("NewAddress","NewToday","LittlePage"):
        selected="Buoy map"
        today=([inlet] if s=="NewToday" else [])+[selected,survey]
    if s in ("SearchResults","ResultsHere","SuggestedResult","DepthResults","TideResults","DarkResults","MissResults","Almanac","Restored","PrivateSearch"):
        selected={"Almanac":"Reef almanac","Restored":"Drift atlas","SuggestedResult":"reef map","DepthResults":"reef depth","TideResults":"reef tides","DarkResults":"qxvz","MissResults":"qxvz"}.get(s,"reef")
        today=([inlet] if s!="ResultsHere" else [])+[selected]+([] if private else [survey])
    if s in ("NoSelection","Chosen"):
        today=[inlet,survey,"Field guide"]
        selected="" if s=="NoSelection" else inlet
    if s=="PrivateStart":
        today=[blank]
        selected=blank
    if s=="TwoPrivate":
        today=[inlet,"Buoy map"]
        selected="Buoy map"
    if s in ("Range","SentRange","Sent","LittleClosed","Kept"):
        today=["Tide watch"] if s in ("Range","LittleClosed") else ["Tide watch",inlet]
        selected=today[-1]
    if s in ("Presenter","PrivatePresenter","Popup","PrivatePopup"):
        selected="Launch deck"
        today=[selected]
    if s=="Translated":
        selected="Entrada norte"
        today=[selected,survey]
    host=hosts.get(selected,"coast.test" if s=="Translated" else "search.test" if selected else "")
    return selected,today,host

def sidebar():
    close={"Popup":"Orphan","PrivatePopup":"Detached"}.get(s)
    content=lights(close)
    for name in ("Toggle Sidebar","Back","Forward","Reload","More"):
        content+=control(name,None,icon(name),square+("margin:0 4px 0 auto" if name=="More" else "margin-right:4px"))
    content=box(content,mid)
    edit={"Home":"Edit","PrivateStart":"PrivateEdit"}.get(s)
    copy={"Copy":"Copied","Clear":"Replace","Batch":"BatchCopy","BatchProposal":"BatchCopy"}.get(s)
    field=icon("Mask") if private else ""
    field+=control("Edit URL",edit,text(host or "Search or enter URL"),mid+"flex:1;min-width:0;height:36px;font-size:13px",reason="Edit example in Reading")
    if host:
        field+=control("Copy Link",copy,icon("Tick" if s in ("Copied","Replace","BatchCopy") else "Copy Link"),square,reason="Copy a link example")
    field+=control("Site controls",None,icon("Site controls"),square,reason="Site actions in C")
    content+=box(field,mid+"margin:0 8px 8px;gap:4px;padding:0 4px 0 10px;height:36px;background:var(--field);border-radius:10px")
    if not private:
        tiles="".join(control("Favourite "+str(i+1),None,badge(i),center+f"width:{(240-GAP)/favorite_columns(240)-GAP}px;height:{TILE}px;background:var(--tile);border-radius:11px") for i in range(4))
        content+=box(tiles,"gap:8px;margin:0 8px 8px")
    name="Private" if private else "Range" if s in ("Range","SentRange") else "Coast"
    content+=box(("" if private else icon("Wave"))+name+("" if private else icon("Down",12)),
                 mid+"padding:0 16px;gap:8px;font-weight:600;height:36px")
    def row(label,index,level=0):
        active=label==selected
        image=icon("Warning") if active and s in crashes else icon("Globe") if label==blank else badge(index)
        style=mid+f"height:{FILL}px;gap:10px;padding:0 8px 0 {8+level*20}px;margin:{(PITCH-FILL)/2}px 8px;border-radius:{R}px;"
        if active:
            style+="background:var(--selected);box-shadow:var(--shadow);"
        if (s=="Unloaded" and label==pin) or (s in ("Undone","Returned") and label!=selected and label!=pin):
            style+="opacity:.58;"
        dest="Chosen" if s=="NoSelection" and label==inlet else None
        item=control(label,dest,image+text(label),mid+"gap:10px;flex:1;min-width:0;height:100%")
        if s=="Private" and active:
            item+=control("Close last tab","Closed",icon("Stop",12),square)
        if s=="Below" and active:
            item+=control("Open row menu","BelowMenu",icon("More"),square)
        return box(item,style)
    if not private and name=="Coast" and s!="Solo":
        content+=row(pin,2)
        content+=control("Range notes",None,icon("Open" if s in ("OpenedFolder","MovedFolder") else "Folder")+"Range notes",mid+"gap:10px;height:41px;padding:0 16px")
        if s in ("OpenedFolder","MovedFolder"):
            content+=row("Field guide",3,1)
            if s=="MovedFolder":
                content+=row(inlet,0,1)
    if today:
        clear="Clear" if s=="Before" else "ClearedPrivate" if s in ("Private","TwoPrivate","Chosen","NoSelection") else None
        content+=box(box("","height:1px;background:#8885;flex:1")+control("Clear",clear,"Clear",center+"height:26px;width:44px"),
                     mid+"padding:0 10px 0 16px;gap:8px;font-size:12px;color:var(--quiet)")
    newtab={"Home":"Recent","Solo":"NoRecent","DarkHome":"DarkRecent","Private":"PrivateBar"}.get(s)
    content+=control("New Tab",newtab,icon("Add")+"New Tab",mid+"height:41px;gap:10px;margin:0 16px;color:var(--quiet)")
    for i,label in enumerate(today):
        content+=row(label,{survey:1,inlet:0}.get(label,i+2))
    if s in ("Failure","Retrying","FailedAgain"):
        warning=icon("Warning",15)+text("History not fully deleted","font-weight:600")+control("Dismiss warning","Dismissed",icon("Stop",12),center+"width:19px;height:20px")
        content+=box(box(warning,mid+"gap:5px")+box("Some history files could not be removed. Ararat will try again.","font-size:11px;color:var(--quiet)")+
            control("Try Again","Retrying" if s!="Retrying" else None,"Try Again",center+"background:var(--tile);padding:3px 9px;border-radius:10px;align-self:flex-start"),
            column+"margin:auto 8px 8px;padding:10px;gap:6px;background:var(--field);border-radius:10px;font-size:12px")
    dock_style=center+"width:32px;height:32px;border-radius:6px;"
    spaces="" if private else box(icon("Wave",16)+icon("Peak",15),"gap:14px;color:var(--quiet)")
    dock=control("Library",None,icon("Library",18),dock_style)+spaces+control("Add",None,icon("Add",18),dock_style)
    content+=box(dock,mid+"justify-content:space-between;height:50px;padding:9px 10px 9px 9px;"+("" if s in ("Failure","Retrying","FailedAgain") else "margin-top:auto"))
    return box(content,column+"width:240px;height:100%")

def coast():
    return """<svg aria-hidden="true" viewBox="0 0 580 135" width="100%" style="border-radius:12px;display:block;background:#d8e8df">
    <circle cx="426" cy="48" r="28" fill="#f6ba77"/>
    <path fill="#88b5ad" d="M0 73L55 43L107 59L175 24L270 73L310 56L389 80L580 43V135H0Z"/>
    <path fill="#427878" d="M0 87L63 61L122 79L190 58L268 91L580 86V135H0"/>
    <path fill="#275357" d="M580 50L505 63L471 88L355 97L580 106ZM0 109L189 121L249 135H0Z"/>
    <path stroke="#cee9df" stroke-width="2" d="M285 104h87m-145 8h84m21 9h107m-389-26h145m214 18h88"/>
    </svg>"""

def article():
    if s=="NoSelection":
        return box(icon("Mask",44)+box("Private Browsing","font-size:15px;font-weight:600")+box("Pages you open in this window are not saved to your history or workspace.","font-size:12px"),column+center+"gap:10px;flex:1")
    if selected==blank or s in ("Blank","Kept"):
        return ""
    if s in ("Presenter","PrivatePresenter","Popup","PrivatePopup"):
        return box(box("Estuary field study","font-size:36px;font-weight:600")+coast()+button("Present",None if s in popups else "PrivatePopup" if private else "Popup",True),column+center+"gap:22px;margin:auto;width:520px")
    if host=="search.test":
        items=box(icon("Search",20)+selected,mid+"gap:12px;border:1px solid #8885;padding:15px;border-radius:30px;font-size:19px")
        for name,domain in [("Reef survey","reef.test"),("Soundings and charts","depth.test"),("Reef almanac","tides.test")]:
            items+=box(domain+box(name,"font-size:21px;color:var(--ink);margin-top:5px"),column+"margin:18px")
        return box(items,column+"margin:90px auto;width:560px;gap:10px")
    intro=box(icon("Wave",19)+"SOUNDINGS","gap:9px;align-items:center;letter-spacing:2px;font-size:11px;font-weight:700;color:var(--ink)")
    heading=box(selected,"font:600 37px Georgia,serif;margin:18px 0 6px")
    subtitle=box("Field journal　 /　 December 13","color:var(--quiet);font-size:13px;margin-bottom:24px")
    if s in little_states:
        return box(intro+heading+subtitle+coast(),column+"width:520px;margin:auto")
    paragraphs=["The tide turns at the mouth of the inlet. A narrow channel leads past the old jetty to the eastern shore.",
        "At low tide, a stone path links the beach to the island. We marked the crossing with a lantern.",
        "The afternoon tide covered the path again. We returned by boat before dusk."]
    index={"Count":0,"Next":1,"Last":2,"Previous":1,"Focus":0,"Pressed":0}.get(s)
    body=""
    for i,p in enumerate(paragraphs):
        if index is not None:
            p=p.replace("tide",'<mark style="background:'+("#ffad39" if index==i else "#ffef76")+'">tide</mark>')
        if s=="Single":
            p=p.replace("lantern","<mark>lantern</mark>")
        body+=box('<span style="width:100%;white-space:normal;overflow-wrap:anywhere">'+p+"</span>","margin-top:17px;line-height:1.65;font-size:16px")
    return box(intro+heading+subtitle+coast()+body,column+"width:574px;margin:auto")

def findbar():
    index={"Count":1,"Next":2,"Last":3,"Previous":2,"Pressed":1,"Focus":1}.get(s)
    query={"Find":"Find in page","Single":"lantern","Zero":"basalt"}.get(s,"tide")
    count=f"{index} of 3" if index else {"Single":"1 of 1","Zero":"Not found","Pending":icon("Loading",14)}.get(s,"")
    field=control("Enter search text",{"Find":"First","Single":"Zero","Zero":"Find"}.get(s,"Single"),query,
        mid+"padding-left:4px;width:215px;height:30px;font-size:13px;"+("color:var(--quiet)" if s=="Find" else ""))
    field+=box(count,mid+"width:64px;font-size:12px;color:"+("#c6242a" if s=="Zero" else "var(--quiet)"))
    prev,nxt={1:("Last","Next"),2:("Count","Last"),3:("Next","Count")}.get(index,(None,None))
    if s=="Focus":
        nxt="Pressed"
    for name,glyph,dest in [("Previous match","Up",prev),("Next match","Down",nxt),("Close find","Stop","Read")]:
        style=center+"width:25px;height:24px;border-radius:5px;"
        if (s,glyph) in (("Previous","Up"),("Pressed","Down")):
            style+="background:#0002;"
        if s=="Focus" and glyph=="Stop":
            style+="outline:3px solid #3983f2;"
        if s=="Zero" and glyph!="Stop":
            style+="opacity:.35;"
        field+=control(name,dest,icon(glyph,12),style,glyph=="Stop","No other match to show")
    return box(field,mid+shadow+at(410,0,380,36)+"gap:2px;padding:0 8px;background:var(--menu);border-radius:8px;z-index:3")

def failure():
    crashed=s in crashes
    primary={"Crash":"Reloading","PinCrash":"PinLoading","Offline":"Retry","DNS":"Again","Again":"Retry"}.get(s,"PrivateReload")
    title="This page crashed" if crashed else "You’re offline" if s=="Offline" else "This site can’t be reached"
    msg=f"Something went wrong while showing {host}. Reloading usually brings it back." if crashed else f"Ararat can’t reach {host}. Check your network connection and try again."
    content=icon("Sad" if crashed else "Offline",44)+box(title,"font-size:20px;font-weight:600")+box(msg,"width:420px;font-size:13px;text-align:center;justify-content:center")
    choices=button("Reload" if crashed else "Try Again",primary,True)
    if crashed:
        choices+=button("Archive Tab" if s in ("Crash","CurrentCrash") else "Close Tab",{"Crash":"Archived","PinCrash":"Unloaded"}.get(s,"Closed"))
    content+=box(choices,"gap:10px;margin-top:6px")
    if not crashed:
        content+=box("ERR_INTERNET_DISCONNECTED" if s=="Offline" else "ERR_NAME_NOT_RESOLVED","font:11px monospace;color:var(--quiet)")
    return box(content,column+center+"flex:1;gap:13px")

def toast():
    undo=s in ("Clear","UndoHover","UndoPress","UndoFocus","Batch","BatchProposal")
    if not undo and s not in ("Copied","Replace","BatchCopy","LittleCopy"):
        return ""
    archived=s in batch
    label=("Tabs archived" if archived else "Tabs cleared") if undo else "Link copied"
    if undo:
        style={"UndoHover":"background:#fff2","UndoPress":"background:#fff4","UndoFocus":"outline:3px solid #6cb3ff"}.get(s,"")
        target="Returned" if archived else "UndoPress" if s=="UndoHover" else "Undone"
        label+=control("Undo",target,"Undo",center+"margin-left:auto;height:28px;width:52px;border-radius:6px;font-weight:600;"+style)
    else:
        label=f'<span role="status" aria-label="{label}" style="display:flex;align-items:center;gap:8px">{icon("Copy Link",14)}{label}</span>'
        if s=="LittleCopy":
            return box(label,center+"position:absolute;bottom:16px;left:50%;transform:translateX(-50%);height:40px;background:#2b2b30;color:white;padding:0 12px;border-radius:11px;font-size:13px;font-weight:500")
    spoken="Tabs cleared" if s=="Batch" else "Tabs archived" if s=="BatchProposal" else "Tabs cleared" if undo else ""
    if spoken:
        label=f'<span role="status" aria-label="{spoken}. Undo available." style="display:flex;align-items:center;flex:1">{label}</span>'
    return box(label,center+f"position:absolute;bottom:16px;left:50%;transform:translateX(-50%);width:{200 if undo else 144}px;height:40px;gap:8px;background:#000d;color:white;padding:0 14px;border-radius:8px;font-size:13px;z-index:5")

def little(popup=False,back=False):
    empty=s in ("Blank","Kept")
    profile="Lab" if s=="Switched" else "Default"
    dest="Lake" if s=="Switched" else "Coast"
    close={"Little":"LittleClosed","Orphan":"PopupClosed","Nested":"Parent","Detached":"Gone","Parent":"PopupClosed",
           "Popup":"Presenter","PrivatePopup":"PrivatePresenter"}.get(s)
    bar=lights(close if not back else None)
    if private:
        bar+=box(icon("Mask")+text("slides.test"),mid+"gap:8px;margin-left:10px;flex:1")
    else:
        linked=s=="Little" and not back
        bar+=control("Profile","Profiles" if linked else None,box("","background:#82c8c3;width:8px;height:8px;border-radius:50%")+profile+icon("Down",11),
            center+"width:88px;gap:5px;height:28px;background:#ffffff1f;border-radius:8px",reason="Requires associated window" if s in ("Orphan","Nested","Parent") else "Example in Little Window")
        address="Search or enter URL" if empty else "slides.test" if popup else "buoy.test" if s=="LittlePage" else "coast.test"
        bar+=control("⌘L","LittleEdit" if linked else "BlankEdit" if s=="Blank" else None,icon("Lock",12)+address,
            center+"flex:1;min-width:0;padding-left:16px;white-space:nowrap;gap:6px;color:#ddd;padding-right:"+("28px" if empty else "94px"),reason="Keyboard example in Little Window")
        bar+=control("Copy Link","LittleCopy" if linked else None,icon("Copy Link"),square+"margin-right:5px;"+("opacity:.4" if empty else ""),reason="Disabled without URL" if empty else "Copy shown in Little Window")
        bar+=control("Extensions","Extensions" if linked else None,icon("Puzzle"),square+"margin-right:8px",reason="Extension actions in C")
        open_target={"Little":"Sent","OpenHover":"OpenPress","OpenPress":"Sent","OpenFocus":"Sent","Keep":"Kept","Refusal":"Stayed"}.get(s)
        style={"OpenHover":"background:#fff3","OpenPress":"background:#ffffff4d","OpenFocus":"outline:3px solid #6499ff"}.get(s,"")
        main=control("Open in "+dest+" (⌘O)",open_target,"Open in "+dest+box("⌘O","opacity:.8;font-size:11px"),
            center+"border-radius:7px 0 0 7px;gap:7px;width:135px;height:28px;"+style,reason="Disabled without URL" if empty else "Move shown in Little Window")
        main+=control("Choose space","Spaces" if linked else "ChevronMenu" if s=="Chevron" else None,icon("Down",12),center+"height:28px;width:24px;border-left:1px solid #fff2;"+("background:#fff3" if s=="Chevron" else ""),reason="Disabled without URL" if empty else "Menu shown in Little Window")
        bar+=box(main,"background:#ffffff1f;border-radius:7px;margin-right:8px;"+("opacity:.4" if empty else ""))
    bar=box(bar,mid+f"height:48px;background:{color('LittleWindowMetrics.barBackground')};color:{color('LittleWindowMetrics.barText')};font-size:13px;box-shadow:inset 0 -1px #ffffff14")
    if popup:
        action=button("Present again","Nested",True) if s in ("Orphan","Parent") and not back else ""
        body=box(box("07　 /　 ESTUARY STUDY","letter-spacing:2px;font-size:12px")+box("Reading the current","font:34px Georgia,serif")+coast()+action,column+center+"gap:17px;width:500px;margin:auto;color:#255253")
    else:
        body=article()
    return box(bar+box(body,"flex:1;background:#fbfaf6;color:#162c2e;--ink:#2f6f73;--quiet:#465e61")+toast(),
        column+shadow+"width:640px;height:"+("408" if popup else "400")+"px;border-radius:10px;overflow:hidden;position:relative;background:#fff")

def little_menu():
    if state=="Extensions":
        return box("".join(control(name,None,badge(i),square,reason="Extension actions in C") for i,name in enumerate(["Fern","Peak","Buoy"])),
                   floating+"top:45px;right:158px;padding:8px;gap:4px;background:#2c2c30;color:white")
    profiles=state=="Profiles"
    filtered=state in ("Filter","ChevronFilter")
    rows=[("Default","Little"),("Lab","Switched")] if profiles else [("Range","SentRange")] if filtered else [("Coast","Sent"),("Range","SentRange")]
    content="" if profiles else control("Filter spaces",("ChevronMenu" if filtered else "ChevronFilter") if s=="Chevron" else ("Spaces" if filtered else "Filter"),icon("Search",14)+("ran" if filtered else "Search"),mid+"height:26px;padding:0 6px;background:#fff1;gap:6px;border-radius:6px")
    for name,dest in rows:
        selected=name in ("Default","Coast")
        fill="background:#fff2;" if selected and not profiles else ""
        content+=control(name,dest,box(icon("Tick",13) if selected and profiles else "","width:16px")+name,mid+"padding:0 5px;height:24px;gap:4px;border-radius:5px;"+fill,name=="Default",cls="option")
    return box(content,column+floating+"top:45px;background:#2c2c30;color:white;padding:5px;font-size:13px;"+("left:80px;width:200px" if profiles else "right:8px;width:210px"))

def switcher():
    choice=["Switcher","Second","Third"].index(state)
    tiles=""
    for i,name in enumerate([survey,blank,pin]):
        active=i==choice
        pic=coast() if i==0 else icon("Globe",22) if i==1 else box(icon("Leaf",18),center+"width:22px;height:22px;background:#476441;color:white;border-radius:6px")
        image=box(pic,center+"width:156px;height:104px;background:#f7f8f7;color:#3e5057;border-radius:6px")
        label=box((icon("Globe") if i==1 else badge(i+1 if not i else i))+text(name),mid+"height:16px;gap:6px;font-size:12px")
        tiles+=box(image+label,column+"padding:8px;gap:13px;border-radius:10px;"+("background:var(--accent);color:white" if active else ""))
    body=box(tiles,shadow+"background:var(--menu);padding:10px;gap:4px;border-radius:14px")
    body+=hints([("⌃Tab Next",["Second","Third","Switcher"][choice]),("⌃⇧Tab Previous",["Third","Switcher","Second"][choice]),
                 ("Release ⌃ Switch",["SwitchedTab","BlankTab","SwitchPin"][choice]),("Esc Cancel","Cancelled")])
    return box(body,column+"position:absolute;left:50%;transform:translateX(-50%);top:265.5px;z-index:7;align-items:center")

def settings():
    ready=state=="Ready"
    options=["General","Profiles","Spaces","Little Window","Shortcuts","Websites","Privacy","About"]
    nav=lights(None if ready else "Home")
    for option in options:
        active=option==("About" if ready else "Spaces")
        nav+=control(option,None,option,mid+"padding:0 12px;height:34px;border-radius:8px;"+("background:#0001;font-weight:600" if active else ""),reason="Settings in E")
    heading="About" if ready else "Spaces"
    info=box("Ararat 1.4 is ready" if ready else "Coast","font-weight:600")+box("Restarting brings your windows back" if ready else "Default","font-size:12px;color:var(--quiet)")
    action=button("Restart to Update",None,True,reason="Updater restart outside the mock") if ready else ""
    row=box(box(info,column+"gap:4px;flex:1")+action,mid+"padding:16px;background:white;border:1px solid #0001;border-radius:10px")
    inner=box(heading,"font-size:16px;font-weight:600")+box("Ararat" if ready else "Spaces","font-size:27px;font-weight:600;margin:42px 0 14px")+row
    return box(box(nav,column+"padding:0 10px;width:180px;background:#e6e7ea")+box(inner,column+"padding:18px 28px;flex:1"),
        shadow+at(140,80,760,540)+"background:#f6f6f7;border-radius:12px;overflow:hidden;z-index:7")

def overlay():
    if state in panels:
        return panel()
    if state in ("Switcher","Second","Third"):
        return switcher()
    if state=="BelowMenu":
        return box(control("Archive Tabs Below","BatchProposal","Archive Tabs Below",mid+"height:26px;padding:0 10px;border-radius:5px",cls="option"),floating+"left:202px;top:358px;padding:5px;width:202px")
    if state in ("EditMenu","BatchMenu"):
        arch=state=="BatchMenu"
        name="Undo Archive Tabs" if arch else "Undo Clear Tabs"
        return box(control(name,"Returned" if arch else "Undone",name,mid+"padding:0 12px;height:26px;border-radius:5px",cls="option"),
                   floating+"top:42px;left:253px;width:220px;padding:5px")
    if state=="Settings":
        return settings()
    if state=="Password":
        return box(box("Save password?","font-weight:600")+box("coast.test　 ·　 maren")+box("••••••••")+
            box(button("Cancel","Home",back=True)+button("Save",None,True,reason="Password flow in C"),"gap:12px"),column+floating+"top:88px;left:12px;width:285px;padding:18px;gap:16px")
    return little_menu()

def browser_error():
    if s=="Refused":
        body=box("This site can’t be reached","font-size:24px")+box(host+" refused to connect.")+box("ERR_CONNECTION_REFUSED","font-size:12px")+button("Reload","NativeRetry",True)
    else:
        body=box("Your connection is not private","font-size:20px;font-weight:600")+box("Attackers might be trying to steal your information from "+host+".")+box("NET::ERR_CERT_DATE_INVALID","font-size:11px")
        advanced=s=="Advanced"
        body+=box(button("Hide advanced" if advanced else "Advanced","Certificate" if advanced else "Advanced",back=advanced)+button("Back to safety","Home",True),"gap:12px")
        if advanced:
            body+=box("The certificate for "+host+" has expired.")+control("Proceed (unsafe)",None,"Proceed to "+host+" (unsafe)","text-decoration:underline",reason="Standard browser action outside D")
    return box(icon("Warning",44)+body,column+center+"margin:auto;gap:15px;width:420px;text-align:center")

def regular():
    bar=sidebar()
    if s in crashes or s in ("Offline","DNS","Again"):
        content=failure()
    elif s in ("Certificate","Advanced","Refused"):
        content=browser_error()
    elif s in ("Retry","Reloading","PinLoading","NativeRetry","PrivateReload"):
        content=box(icon("Loading",30),center+"flex:1;color:var(--ink)")
    else:
        content=article()
    if s in find_states:
        global locked
        if s in ("First","Pending"):
            locked=False
            content+=control("(by itself)",automatic[s],"",full)
        content+=findbar()
    if s=="Read":
        content+=control("⌘F","Find","",full)
    if s in ("Clear","Batch","BatchProposal"):
        content+=control("Wait five seconds (by itself)","Expired" if s=="Clear" else "BatchExpired","",full)
    if s in ("Replace","BatchCopy"):
        content+=control("Edit menu","EditMenu" if s=="Replace" else "BatchMenu","Edit",at(13,8,56,23)+center+"background:#eeeef0;border-radius:6px;font-size:13px")
    content+=toast()
    return bar+box(content,"position:relative;width:790px;height:680px;margin-top:10px;border-radius:11px;background:var(--paper);box-shadow:0 1px 5px #0002")

def render():
    global s,locked,private,selected,today,host
    s="Home" if state in ("Closed","ClearedPrivate") else openers.get(state,state)
    private=s in private_states
    dark=private or s.startswith("Dark") or s=="Offline"
    locked=state in openers or state in automatic
    selected,today,host=workspace()
    bg=DARK if dark else "#c0d9d7"
    theme=f"--accent:{graphite if private else TEAL};--shadow:0 1px 2px #0001;"
    theme+=("--quiet:#c3beca;--menu:#37343d;--field:#ffffff1a;--tile:#ffffff14;--selected:#ffffff32;--over:#ffffff14;--paper:#202829;--glass:#18181bf5;--ink:#8fd3d7;color:#ebebeb;" if dark else "--quiet:#435158;--menu:#f4f5f6;--field:#ffffff8c;--tile:#00000014;--selected:white;--over:#0000000f;--paper:#fcfcfa;--glass:#ffffffeb;--ink:#2f6f73;color:#1d1d1f;")
    small=s in little_states
    if small:
        body=little()
    elif s in popups:
        body=regular() if s in ("Popup","PrivatePopup") else ""
        if s=="Nested":
            body+=box(little(True,True),at(80,68,640,408))
        body+=box(little(True),at(316 if s=="Nested" else 272,196 if s=="Nested" else 128,640,408)+shadow)
    elif s in ("Gone","PopupClosed"):
        body=""
    elif s=="Ready":
        body=settings()
    else:
        body=regular()
    if state in openers:
        locked=state in automatic
        dim="background:rgba(20,20,24,.28);" if state in panels else ""
        if state in ("Settings","Switcher","Second","Third"):
            body+=box("",full+"z-index:5")
        else:
            body+=control("Dismiss",openers[state],"",full+"z-index:5;"+dim,True)
        body+=overlay()
    locked=False
    if state in automatic and s not in ("First","Pending"):
        body+=control("(by itself)",automatic[state],"",full+"z-index:20")
    size="width:640px;height:400px;border-radius:10px;"+shadow if small else "width:1040px;height:700px;"
    if not body or s in ("Orphan","Nested","Parent","Detached","Ready"):
        bg="#dde6e6"
    window=box(body,theme+size+f"position:relative;overflow:hidden;background:{bg}","proto")
    return box(window,center+"width:1040px;height:700px;background:#dde6e6")

for state in titles:
    links=[]
    m.screen(state,titles[state],render(),links)

captions={k:group+" › "+m.screens[k][0] for group,grid in flows for row in grid for k in row if k}
documents=[]
for filename in ("spec.md","spec.ja.md"):
    content=(Path(__file__).resolve().parents[1]/filename).read_text()
    starts=re.findall(r"\[mock\]\(mock/index.html#(\w+)\)",content)
    decisions=re.findall(r"\[([^\]]+)\]\(mock/index.html#(\w+)\)",content.split("## Screen decisions" if filename=="spec.md" else "## 画面の決定")[1])
    assert decisions and all(captions[key]==label for label,key in decisions)
    documents.append((starts,decisions))
assert documents[0]==documents[1]
seen=set(starts)
for _ in m.screens:
    seen.update(t[1][1:] for k in list(seen) for t in m.screens[k][2] if t[1])
assert seen==set(m.screens),set(m.screens)-seen

for key,owner in openers.items():
    if key not in automatic and key not in ("Settings","Switcher","Second","Third"):
        assert ("Dismiss","#"+owner,"back") in m.screens[key][2],key
for key,normal,forced in [("Terms","Unavailable","Unavailable"),("Unavailable","ResultsHere","SearchResults"),("Address","NewAddress","NewToday")]:
    outcomes={label:target for label,target,*_ in m.screens[key][2]}
    assert outcomes["↩ Open"]=="#"+normal and outcomes["⌘↩ Open in new tab"]=="#"+forced
assert url not in m.screens["PrivateEdit"][1] and url in m.screens["PrivateTyped"][1]
assert all(m.screens[key][1]==m.screens["Home"][1] for key in ("Closed","ClearedPrivate"))
m.build(flows,__file__)
