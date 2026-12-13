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
.proto{font-size:14px;line-height:1.2}
.proto svg{display:block}
.proto .text{min-width:0;white-space:nowrap;text-overflow:ellipsis;overflow:hidden;flex:1}
.proto a.hot:not([data-kind="tile"]):hover{filter:brightness(.92);box-shadow:inset 0 0 0 1px currentColor}
.proto a.hot:not([aria-label="Dismiss"]):not([aria-label="(by itself)"]):before{content:"";position:absolute;left:50%;top:50%;transform:translate(-50%,-50%);min-width:44px;min-height:44px;width:100%;height:100%;z-index:-1}
.proto a.hot{isolation:isolate}
.proto a.hot[data-kind="action"]:hover{background:var(--over)}
.proto a.hot[data-kind="option"]:hover{background:#2f6f73;color:white}
"""
m = Mock("page-site", "Ararat page actions", dict(canvas="#f1f3f3", fg="#182a2e", muted="#495d61",
         accent=TEAL, border="#c4cecf"), FONT, CSS, "2026-12-13T13:38:33Z", size=(1000, 700))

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
    event = f"""oncontextmenu="location.hash='{target}';return false" """ if "right-click" in label else ""
    return f'<a class="hot" {event}href="#{target}" aria-label="{escape(label)}" data-kind="{cls}" style="display:flex;{style}">{body}</a>'

def lights():
    colors=["#fe6058","#ffbe30","#29c842"]
    items=""
    for i,name in enumerate(("Close window","Minimize","Enter fullscreen")):
        items+=control(name,None,"",f"background:{colors[i]};width:14px;height:14px;border-radius:50%;border:1px solid #0001;z-index:3")
    return box(items,"gap:9px;width:80px;padding-left:12.5px;align-items:center;height:46px")

paths.update({
    "Copy Link":"M8 8h12v13H8zM5 16H3V3h12v2",
    "Tick":"M4 12l5 5L20 6", "Pause":"M8 5v14m8-14v14",
    "Remove":"M4 6h16M9 3h6M6 6l1 15h10l1-15M10 10v7m4-7v7",
    "Launch":"M19 13v7H4V5h7M14 3h7v7M11 13L21 3",
    "Region":"M3 9V3h6M15 3h6v6M21 15v6h-6M9 21H3v-6M8 12h8m-4-4v8",
    "Full":"M3 7V4h4m4 0h2m4 0h4v3m0 4v2m0 4v3h-4m-4 0h-2m-4 0H3v-3m0-4v-2",
    "Key":"M10 14a6 6 0 1 1 3 3l-4 4H3v-4zM16 8h.1",
    "Mask":"M2 6l10 3 10-3v6q-1 10-10 3Q3 22 2 12zM6 12l2 1m8 0 2-1",
    "File":"M5 2h9l5 5v15H5zM14 2v6h5M9 13h6m-6 4h5",
    "Bell":"M4 17h16l-2-4V9a6 6 0 0 0-12 0v4zM10 20q2 3 4 0",
    "Mic":"M9 5a3 3 0 0 1 6 0v6a3 3 0 0 1-6 0zM5 11a7 7 0 0 0 14 0M12 18v4",
    "Camera":"M2 6h13v12H2zM15 10l7-4v12l-7-4",
    "Shield":"M12 2l9 4q0 13-9 16Q3 19 3 6zM8 12l3 3 5-6",
    "Downloads":"M12 3v12m-5-5 5 5 5-5M3 15v6h18v-6",
    "Archive":"M3 4h18v4H3zM5 8v12h14V8M10 12h4"
})

flows = [
    ("Read the address", [
        ["Host", "Hover", "Press", "Edit", "Secure"],
        ["DarkHost", "DarkHover", "DarkPress", "DarkEdit", "DarkSecure"],
        ["Focus", "CopyHover", "CopyPress", "Copied", "CopyFocus"],
        ["DarkFocus", "DarkCopyHover", "DarkCopyPress", "DarkCopied", "DarkCopyFocus"],
        ["SiteFocus", "SiteHover", "SitePress"],
        ["DarkSiteFocus", "DarkSiteHover", "DarkSitePress"]]),
    ("Recognise the page", [
        ["NoTab", "Pending", "Blank", "NewTab"],
        ["Long", "Narrow", "IPv6", "Private"],
        ["Internal", "LongInternal", "File", "LongFile"],
        ["Data", "Offline", "Retry", "PrivateInternal"]]),
    ("Use page offers", [
        ["Offers", "Languages", "Translating", "Translated", "Restore"],
        ["TwoOffers", "HiddenOffer", "TranslateFailure", "LanguageError", "FailedTranslation"],
        ["Password", "SaveOffer", "Translation", "TranslationMenu", "PlainTranslation"],
        ["OriginalMenu"]]),
    ("Answer a page", [
        ["Confirm", "Camera", "Blocked", "Tooltip", "Allowed", "Once"],
        ["OtherTab", "Dismissed", "Together", "Notifications", "AnotherRequest", "SecondRequest"],
        ["Location", "LocationClosed", "LocationBlocked", "LongOrigin", "LongClosed", "LongBlocked"],
        ["Waiting", "Split", "SplitAnswered", "SplitBlocked", "NextBlocked", "NarrowPrompt"],
        ["Midi", "MidiClosed", "MidiBlocked", "NarrowClosed", "NarrowBlocked"],
        ["Auth", "Unauthorized", "Unsaved", "Leave", "ClosedTab"]]),
    ("Manage extensions", [
        ["Context", "ActionMenu", "Removal", "Removed", "GridRemoval", "PinnedRemoval"],
        ["TileContext", "TileMenu", "TileRemoval", "TileRemoved", "PrivatePopup", "ShortcutNotice"],
        ["Managed", "ManagedMenu", "Manage", "Unpinned", "FernPopup", "DarkPopup"],
        ["Store", "Install", "InstallNotice", "Installed", "Grid", "GridPopup"],
        ["PinGrid", "PinMenu", "PinnedGrid", "UnpinMenu", "Pinned"]]),
    ("Use pinned actions", [
        ["One", "PinHover", "PinPress", "Popup", "PinFocus"],
        ["Two", "Three", "OverflowThree", "ThreeMenu", "OverflowTwo"],
        ["OverflowOne", "Wrapped", "TilePopup", "ThreeRemoval", "LongBadge"],
        ["Disabled", "Peek", "PeekToast", "WideFive"]]),
    ("Change site permissions", [
        ["BlockedPanel", "CameraMenu", "AllowedPanel", "ResetMenu", "DefaultPanel"],
        ["ManagedPage", "ManagedPanel", "ChangedPage", "ResetPage", "AskPage"],
        ["RefusedPage", "Rejected", "RejectedMenu", "AskPanel"],
        ["PictureStart", "Picture", "PictureMenu", "PictureBlock", "PicturePage"]]),
    ("Check site decisions", [
        ["NotificationsBlocked", "NotificationsBlockedPanel", "NotificationsAllowed", "NotificationsAllowedPanel"],
        ["BothBlocked", "BothBlockedPanel", "CameraDenied", "CameraDeniedPanel"],
        ["NotificationsDenied", "NotificationsDeniedPanel", "BothAllowed", "BothAllowedPanel"],
        ["TogetherBlocked", "TogetherBlockedPanel", "TogetherAllowed", "TogetherAllowedPanel"]]),
    ("Inspect the connection", [
        ["Http", "Warning", "Certificate"],
        ["Details", "Bad", "ErrorPanel"],
        ["BadCertificate", "BadDetails", "InternalPanel"],
        ["FilePanel", "OfflinePanel", "PrivatePanel"]]),
    ("Private transfers", [
        ["PrivateRunDock", "PrivateRun"],
        ["PrivatePaused", "PrivateDock"],
        ["PrivateList", "PrivateSeen", "PrivateEmpty"],
        ["PrivateCancelDock", "PrivateCancel"],
        ["PrivatePausedDock"]]),
    ("Capture a page", [
        ["Capture", "Tools", "Region", "Selection", "Screenshot"],
        ["FullCapture", "FullTools", "Capturing", "FullToast", "RegionFull"],
        ["Large", "LargeTools", "TooLarge", "LargeError", "SelectionFull"],
        ["CaptureFailure", "FailureTools", "FailedCapture", "FailureToast", "CaptureAll"],
        ["ToolFocus", "ToolHover", "ToolPress", "AllToast"]]),
    ("Track a transfer", [
        ["Start", "Flight", "Ring", "Running", "Paused", "Resumed"],
        ["Ask", "Save", "Quiet", "PausedDock", "Missing", "MissingList"],
        ["Finished", "Done", "Seen", "Complete"],
        ["InterruptedDock", "Interrupted", "InterruptedSeen"],
        ["Unknown", "Indeterminate", "UnknownDock", "UnknownList", "Cancelled", "CancelledDock"],
        ["FailedDock", "Failed", "FailedSeen", "Weighted", "WeightedList", "WeightedHistory"],
        ["BlockedDock", "Unsafe", "BlockedSeen", "Kept", "KeptList", "Idle"]]),
    ("Search downloads", [
        ["History", "Recent", "Library", "Filtered", "Cleared"],
        ["Small", "SmallList", "Compact", "NoResults", "SmallActive"],
        ["Previous", "Archive", "Earlier", "AllClear", "Empty"],
        ["HistoryPauseDock", "HistoryPauseList", "HistoryPaused", "Active", "ActiveList"],
        ["HistoryCancelDock", "HistoryCancelList", "HistoryCancel", "EmptyArchive"],
        ["Remaining", "SmallActiveDock", "SmallActiveList", "ActiveOnly"]]),
    ("Open the full history", [
        ["ListRunning", "ListPaused", "ListComplete"],
        ["ListDone", "ListUnknownList", "ListCancelled"],
        ["ListInterrupted", "ListFailed", "ListMissingList"],
        ["ListUnsafe", "ListKeptList"]]),
]
titles = dict(Host="Host · 240 pt",Camera="Camera · temporary grant available",Together="Camera and microphone",
    Notifications="Notifications · two buttons",Tooltip="Blocked · Site controls",InternalPanel="Internal page · capture tiles",
    ErrorPanel="Not Secure · red",Offers="One pin · 72 pt for host",TwoOffers="Two pins · overflow",
    Http="HTTP · no warning glyph",Finished="Complete · unseen",FailedDock="Failed · unseen",
    InterruptedDock="Interrupted · unseen",InterruptedSeen="Interrupted · seen",
    BlockedDock="Blocked · unseen",PrivateDock="Private · unseen",Seen="Complete · seen",
    Installed="Installed · open Site controls",PinGrid="Right-click Fern to pin",PinnedGrid="Right-click Fern to unpin",Popup="Extension popup",Running="Running · 240 × 88 pt",Secure="Secure · one permission",
    OverflowTwo="Two overflow tiles · 199 pt",Narrow="Long host · 164 pt",Library="Downloads · 417 pt",Compact="Downloads · 350 pt",
    RejectedMenu="Change refused on selection",LanguageError="Translation unavailable on selection",
    Quiet="Reduce Motion · skip flight",Weighted="Two transfers · 34 of 100 MB",NextBlocked="Next request · camera blocked",
    Unsaved="Close a tab with unsaved changes",ClosedTab="Only Reef survey remains",Midi="MIDI · two buttons",
    Three="Three pins · drag to 199 pt",Two="Two pins · drag to 199 pt",OverflowThree="Three tiles · unpin Fern",
    Wrapped="Five pins · 173 pt",WideFive="Five pins · 240 pt",Previous="Only earlier sessions",Small="Window · 600 pt",
    Idle="No session entries",AnotherRequest="First request",SecondRequest="Next request",Unknown="Start without total")

def title(key):
    return titles.get(key,re.sub("([a-z])([A-Z])",r"\1 \2",key))

overlays = dict(Edit="Host",DarkEdit="DarkHost",Secure="Host",DarkSecure="DarkHost",
    Languages="Offers",Restore="Translated",SaveOffer="Password",Popup="One",TilePopup="OverflowTwo",
    ActionMenu="Context",TileMenu="TileContext",ManagedMenu="Managed",Install="Store",Removal="Context",TileRemoval="TileContext",
    BlockedPanel="Blocked",CameraMenu="BlockedPanel",AllowedPanel="ChangedPage",ResetMenu="AllowedPanel",DefaultPanel="ResetPage",
    RejectedMenu="Rejected",PictureMenu="Picture",PictureBlock="PicturePage",Warning="Http",ErrorPanel="Bad",
    InternalPanel="Internal",FilePanel="File",OfflinePanel="Offline",PrivatePanel="Private",
    Certificate="Host",Details="Host",BadCertificate="Bad",BadDetails="Bad",
    Tools="Capture",FullTools="FullCapture",LargeTools="Large",FailureTools="CaptureFailure",
    ToolHover="Capture",ToolPress="Capture",ToolFocus="Capture",Save="Ask",Leave="Unsaved",
    ManagedPanel="ManagedPage",Rejected="RefusedPage",Picture="PictureStart",LanguageError="TranslateFailure",
    TranslationMenu="Translation",OriginalMenu="PlainTranslation",AskPanel="AskPage",ThreeMenu="OverflowThree",
    ThreeRemoval="OverflowThree",InstallNotice="Installed",ShortcutNotice="Installed",Grid="Installed",GridPopup="Installed",
    PinGrid="Unpinned",PinMenu="PinGrid",PinnedGrid="Pinned",UnpinMenu="PinnedGrid",FernPopup="Host",PrivatePopup="Private",DarkPopup="DarkHost",GridRemoval="PinGrid",PinnedRemoval="PinnedGrid")
auto = dict(Press="Edit",DarkPress="DarkEdit",Copied="Host",DarkCopied="DarkHost",CopyPress="Copied",DarkCopyPress="DarkCopied",
    SitePress="Secure",DarkSitePress="DarkSecure",PinPress="Popup",PeekToast="Peek",Translating="Translated",
    Retry="Host",ToolPress="Region",Screenshot="Capture",Capturing="FullToast",FullToast="FullCapture",
    TooLarge="LargeError",LargeError="Large",FailedCapture="FailureToast",FailureToast="CaptureFailure",
    Flight="Ring",Resumed="Finished",Indeterminate="UnknownDock",Quiet="Ring",FailedTranslation="TranslateFailure",
    CaptureAll="AllToast",AllToast="Capture")
prompts = {"Confirm","Camera","Together","Location","Notifications","LongOrigin","Split","NarrowPrompt","Auth","AnotherRequest","SecondRequest","NextBlocked","Midi"}
sites = {"Grid","PinGrid","PinnedGrid","Secure","DarkSecure","BlockedPanel","AllowedPanel","DefaultPanel","ManagedPanel","Rejected","Picture","PictureBlock",
         "Warning","ErrorPanel","InternalPanel","FilePanel","OfflinePanel","PrivatePanel","Tools","FullTools","LargeTools","FailureTools",
         "ToolHover","ToolPress","ToolFocus","AskPanel"}
pin_counts = dict(One=1,PinHover=1,PinPress=1,PinFocus=1,Disabled=1,LongBadge=1,Context=1,Managed=1,Peek=1,PeekToast=1,Pinned=1,
    Two=2,Three=3,OverflowThree=3,OverflowTwo=2,OverflowOne=1,Wrapped=5,WideFive=5,TileContext=2,TileRemoved=1,
    Offers=1,TwoOffers=2,HiddenOffer=1,Translated=1,Translating=1)
private_states = {"Private","PrivateInternal","PrivateDock","PrivateList","PrivateEmpty"}
blocked = {"Blocked","Tooltip","BlockedPanel","Rejected","CameraMenu","RejectedMenu","PictureBlock","PicturePage","ManagedPage","RefusedPage","LocationBlocked","LongBlocked","NarrowBlocked","SplitBlocked","NextBlocked","MidiBlocked"}
site_openers = dict(Installed="Grid",Unpinned="PinGrid",Pinned="PinnedGrid",Host="Secure",DarkHost="DarkSecure",Blocked="Tooltip",Tooltip="BlockedPanel",ChangedPage="AllowedPanel",
    ResetPage="DefaultPanel",PicturePage="PictureBlock",Http="Warning",Bad="ErrorPanel",Internal="InternalPanel",File="FilePanel",
    Offline="OfflinePanel",Private="PrivatePanel",Capture="Tools",FullCapture="FullTools",Large="LargeTools",CaptureFailure="FailureTools",
    SiteHover="SitePress",DarkSiteHover="DarkSitePress",SiteFocus="Secure",DarkSiteFocus="DarkSecure",ManagedPage="ManagedPanel",
    RefusedPage="Rejected",PictureStart="Picture",AskPage="AskPanel")
url_examples = dict(Internal="chrome://history",LongInternal="chrome://settings/content/notifications",Manage="chrome://extensions/?id=fern",
    File="cliffs.pdf",LongFile="survey-notes-for-the-western-inlet.pdf",Data="data:",IPv6="[2001:db8::4]",PrivateInternal="chrome://settings",
    Long="charts.western-inlet.coast.test",Narrow="charts.western-inlet.coast.test",Offline="lost.test",Retry="lost.test",Http="pier.test",
    Bad="storm.test",OtherTab="reef.test",LongOrigin="observations.from.the.northern.breakwater.research.coast.test",
    Location="127.0.0.1",Midi="127.0.0.1",ClosedTab="reef.test",Store="store.test",Installed="store.test",Waiting="reef.test")
square=center+"width:24px;height:24px;border-radius:6px;"
floating=column+"position:absolute;background:var(--menu);box-shadow:0 8px 32px #0003,0 0 0 1px #8885;border-radius:10px;z-index:8;"
focus="box-shadow:0 0 0 3px color-mix(in srgb,var(--ink) 55%,transparent);"

def button(label,target,back=False,primary=False):
    return control(label,target,label,center+"height:30px;padding:0 12px;border-radius:8px;font-size:13px;"+
        ("background:var(--ink);color:var(--panel)" if primary else "background:var(--field);border:1px solid #8886"),back,reason="Owned by the system")

def menu(items,x,y,width=194):
    cells=""
    for label,target in items:
        cells+=control(label,target,label,"height:27px;align-items:center;padding:0 10px;border-radius:5px;"+
            ("opacity:.45" if not target else ""),reason="Unavailable in this state",cls="option")
    return box(cells,floating+f"top:{y}px;left:{x}px;width:{width}px;padding:5px;font-size:13px;z-index:10")

def pins(count,overflow):
    cells=""
    for i in range(count):
        targets=dict(One="PinHover",PinHover="PinPress",PinFocus="Popup",Context="ActionMenu",TileContext="TileMenu",
                     Managed="ManagedMenu",OverflowTwo="TilePopup",Peek="PeekToast",OverflowThree="ThreeMenu")
        target=targets.get(s) if not i else None
        index=i+int(s in ("Two","OverflowTwo","TileRemoved"))
        name=["Fern","Swell","Ridge","Sail","Day"][index]
        if target in ("ActionMenu","TileMenu","ManagedMenu","ThreeMenu"):
            name+=" (right-click)"
        size=(w-8)/favorite_columns(w)-8 if overflow else 24
        style=center+f"position:relative;width:{size}px;height:{32 if overflow else 24}px;border-radius:6px;"
        if overflow:
            style+="background:var(--field);"
        if s=="Disabled":
            style+="opacity:.36;"
        if s=="PinFocus":
            style+=focus
        if s in ("PinHover","PinPress") or state=="Popup":
            style+="background:var(--press);" if s=="PinPress" else "background:var(--over);"
        image=badge((index+2)%5)
        if not i and s in ("One","PinHover","PinPress","LongBadge","Three","OverflowThree","TileContext"):
            image+=box("99+" if s=="LongBadge" else "3",center+"position:absolute;bottom:1px;right:2px;background:#be4646;color:white;font:bold 9px system-ui;border-radius:4px;padding:0 2px")
        cells+=control(name,target,image,style,reason="Disabled here" if s=="Disabled" else "Extension-specific action shown in One")
    return box(cells,"flex-wrap:wrap;gap:0 8px;margin:0 8px 8px" if overflow else "gap:4px")

def header():
    buttons=lights()
    for name in (["Toggle Sidebar"] if w>=232 else [])+["Back","Forward"]+(["Reload"] if w>=200 else [])+["More"]:
        buttons+=control(name,None,icon(name),square+("margin:0 4px 0 auto" if name=="More" else "margin-right:4px"))
    prefix="Dark" if dark else ""
    mode=s.removeprefix("Dark")
    count=pin_counts.get(s,0)
    translate=s in ("PlainTranslation","TranslateFailure","Offers","TwoOffers","Translation","Translated","Translating","FailedTranslation","LanguageError")
    password=s in ("Password","Offers","TwoOffers","HiddenOffer","Translated","Translating")
    internal=host.startswith("chrome:")
    available=w-16-8-60-24*(private+internal)-28*(translate+password)
    overflow=count and available-28*count<64
    if s in ("Offers","TwoOffers","Three","OverflowTwo"):
        assert available-28*count==dict(Offers=72,TwoOffers=44,Three=72,OverflowTwo=59)[s]
    field=""
    for show,glyph in [(private,icon("Mask")),(internal,"⚙")]:
        if show:
            field+=box(glyph,center+"width:16px;margin-right:4px")
    value=host or "Search or enter URL"
    fade=host and not internal and s not in ("File","LongFile") and len(value)*6.65>available-(0 if overflow else 28*count)
    label=box(value,"white-space:nowrap;"+("margin-left:auto;min-width:max-content" if fade else "")) if fade else text(value,"" if host else "color:var(--quiet)")
    dest={"Host":prefix+"Hover","Hover":prefix+"Press","Focus":prefix+"Edit"}.get(mode)
    field+=control("Edit URL"+(" (hover)" if mode=="Host" else ""),dest,label,
        "flex:1;min-width:0;overflow:hidden;align-items:center;height:100%;"+
        ("justify-content:flex-end;mask-image:linear-gradient(90deg,transparent,black 16px)" if fade else ""),reason="Command bar shown in Edit")
    if count and not overflow:
        field+=pins(count,False)
    if password:
        field+=control("Save Password…","SaveOffer" if s=="Password" else None,icon("Key"),square,reason="Password sheet shown in Password")
    if translate:
        field+=control("Translate Page",dict(Offers="Languages",Translated="Restore",Translation="TranslationMenu",PlainTranslation="OriginalMenu",TranslateFailure="LanguageError").get(s),"文",square,reason="Language menu shown in Offers")
    if s!="NoTab":
        for kind,name in [("Copy","Copy Link"),("Site","Site controls")]:
            style=square+"position:relative;"
            if mode==kind+"Focus":
                style+=focus
            if mode in (kind+"Hover",kind+"Press") or kind=="Site" and state in sites:
                style+="background:var(--press);" if mode.endswith("Press") else "background:var(--over);"
            target=site_openers.get(s)
            if kind=="Copy":
                target={"Host":prefix+"Copied","CopyHover":prefix+"CopyPress","CopyFocus":prefix+"Copied"}.get(mode)
            image=icon("Tick" if kind=="Copy" and mode=="Copied" else name)
            if kind=="Site" and s in blocked:
                image+=box("",at(17,1,7,7)+"border-radius:50%;background:#f44040")
            if kind=="Copy" and s=="Pending":
                style+="opacity:.35"
            field+=control(name+(" (hover)" if target=="Tooltip" else ""),target,image,style,reason="No committed URL" if s=="Pending" and kind=="Copy" else "Common path shown in Host")
    fill=({"Hover":.14,"Press":.06} if dark else {"Hover":.82,"Press":.4}).get(mode,.1 if dark else .55)
    return box(buttons,"height:46px;align-items:center")+box(field,
        f"margin:0 8px 8px;padding:0 4px 0 8px;align-items:center;height:36px;gap:4px;font-size:13px;background:rgba(255,255,255,{fill});border-radius:11px;"+
        (focus if mode=="Focus" else ""))+(pins(count,True) if overflow else "")
records={
    "second":("tides.csv","3 MB of 4 MB","show cancel pause"),
    "run":("cliffs.zip","31 MB of 96 MB · 20 s left","show cancel pause"),
    "pause":("cliffs.zip","Paused · 31 MB of 96 MB","show cancel resume"),
    "resume":("cliffs.zip","86 MB of 96 MB · 3 s left","show cancel pause"),
    "done":("cliffs.zip","96 MB · coast.test","show open remove"),
    "unknown":("cliffs.zip","31 MB","show cancel pause"),
    "cancel":("cliffs.zip","Canceled","remove"),
    "interrupted":("cliffs.zip","Interrupted","resume remove"),
    "failed":("cliffs.zip","Failed · Network error","remove"),
    "missing":("cliffs.zip","Removed","remove"),
    "unsafe":("cliffs.zip","Blocked · Unsafe","discard keep"),
    "old":("soundings.csv","48 KB · bay.test","show open remove"),
    "older":("harbour-chart.pdf","2 MB · bay.test","show open remove")
}
actions=dict(show=("Show in Finder","Folder"),open=("Open","Launch"),pause=("Pause","Pause"),cancel=("Cancel","Stop"),
    resume=("Resume","Reload"),remove=("Remove","Remove"),keep=("Keep","Tick"),discard=("Discard","Remove"))
lists={
    "Running":("Ring","run"),"Paused":("PausedDock","pause"),"Complete":("Seen","done"),"Done":("Seen","done"),
    "UnknownList":("UnknownDock","unknown"),"Cancelled":("CancelledDock","cancel"),"Interrupted":("InterruptedSeen","interrupted"),
    "Failed":("FailedSeen","failed"),"MissingList":("Missing","missing"),"Unsafe":("BlockedSeen","unsafe"),
    "KeptList":("Kept","done"),"PrivateList":("PrivateSeen","done"),"Recent":("History","run old older"),
    "SmallList":("Small","run old older"),"ActiveList":("Active","run")
}
lists.update(HistoryPauseList=("HistoryPauseDock","pause old older"),HistoryCancelList=("HistoryCancelDock","cancel old older"),
    PrivatePaused=("PrivatePausedDock","pause"),PrivateRun=("PrivateRunDock","run"),PrivateCancel=("PrivateCancelDock","cancel"),
    SmallActiveList=("SmallActiveDock","run"),WeightedList=("Weighted","run second"))
dock_lists={dock:key for key,(dock,_) in lists.items()}
unseen={"InterruptedDock":"Interrupted","Finished":"Done","FailedDock":"Failed","BlockedDock":"Unsafe","PrivateDock":"PrivateList"}
dock_lists.update(unseen,Seen="Complete")
private_states.update(k for k in dock_lists if k.startswith("Private"))
progress={"run":.32,"resume":.9,"unknown":.25,"pause":.32,"second":.75}
library_targets=dict(Recent="Library",SmallList="Compact",ActiveList="ActiveOnly",
    HistoryPauseList="HistoryPaused",HistoryCancelList="HistoryCancel",SmallActiveList="SmallActive",WeightedList="WeightedHistory")
history=dict(Filtered=("History","old older"),Cleared=("Active",""),Remaining=("Active","run"),Empty=("Idle",""),
    NoResults=("Small",""),Earlier=("Previous","old older"),AllClear=("Idle",""),Archive=("Previous",""),EmptyArchive=("Idle",""))
for key,(dock,items) in lists.items():
    overlays[key]=dock
    if dock not in private_states:
        history.setdefault(library_targets.get(key,"List"+key),(dock,items))

def dock():
    library=s in history
    dest=history[s][0] if library else dock_lists.get(s)
    if s in ("Previous","Idle"):
        dest="Archive" if s=="Previous" else "EmptyArchive"
    status=history[s][1] if library else lists.get(dest,("",""))[1]
    if s in ("Filtered","NoResults","Cleared","Ring","Flight","Indeterminate","Resumed"):
        status=dict(Resumed="resume",Indeterminate="unknown").get(s,"run")
    arc=(31+3)/(96+4) if status=="run second" else progress.get(status.split(" ")[0])
    ring_color="var(--ink)"
    if s in unseen and status=="done":
        ring_color=TEAL
        arc=1
    ring=""
    if arc:
        ring=f'<svg width="32" height="32" style="position:absolute;inset:0;color:{ring_color}"><circle cx="16" cy="16" r="12" stroke="currentColor" stroke-width="2" fill="none" pathLength="100" stroke-dasharray="{arc*100} 100"/></svg>'
    style=center+"width:32px;height:32px;border-radius:6px;position:relative;"
    if library and not arc:
        style+="background:var(--ink);color:var(--panel)"
    if s in unseen:
        tint=TEAL if status=="done" else "#b3261e"
        ring+=box("",at(24,1,7,7)+f"border-radius:50%;background:{tint};box-shadow:0 0 0 1.5px var(--panel)","result-dot")
    left=control("Exit Library" if library else "Library (hover 0.2 s or click)" if s in dock_lists else "Library",dest,ring+icon("Library"),style,library,reason="Regular Archive shown in Previous" if not private else "No private history to open")
    dots="" if private else box(box("C",center+"background:var(--field);border-radius:6px;width:34px;height:24px")+box("G",center+"width:34px;height:24px"),center)
    return box(left+dots+control("Add",None,icon("Add"),square),f"position:absolute;bottom:9px;left:9px;right:9px;align-items:center;justify-content:space-between")

def download_row(kind,library):
    name,status,commands=records[kind]
    if library:
        status=dict(run="31/96 MB, 20 s left",pause="Paused · 31/96 MB",done="96 MB",old="48 KB",older="2 MB").get(kind,status)
    compact=library and w-129<264
    targets=dict(pause="Paused",resume="Resumed",cancel="Cancelled",remove="Idle",keep="KeptList",discard="Idle")
    if state in ("WeightedList","WeightedHistory","SmallActiveList","SmallActive","ListUnknownList"):
        targets={}
    elif state.startswith("Private"):
        targets=dict(pause="PrivatePaused",resume="PrivateRun",cancel="PrivateCancel",remove="PrivateEmpty")
    elif state in ("Recent","HistoryPauseList","HistoryCancelList","Library","HistoryPaused","HistoryCancel","SmallList","Compact","Filtered"):
        targets=dict(pause="HistoryPaused" if library else "HistoryPauseList",resume="Library" if library else "Recent",cancel="HistoryCancel" if library else "HistoryCancelList")
        if w==350 or state=="SmallList":
            targets={}
    elif library:
        targets=dict(pause="ListPaused",resume="ListRunning",cancel="ListCancelled",remove="Empty",keep="ListKeptList",discard="Empty")
    elif state=="UnknownList":
        targets.pop("pause")
    cells=""
    for cmd in commands.split():
        label,glyph=actions[cmd]
        reason="Opens Finder or the file’s application" if cmd in ("show","open") else "Same command as in the single-file example"
        cells+=control(label+" · "+name,targets.get(cmd),icon(glyph,14),center+"width:28px;height:28px;border-radius:6px",reason=reason)
    width=(w-129 if library else 240)-32-32*len(commands.split())
    limit=int(width/6.2)
    def middle(value):
        return value if len(value)<=limit else value[:limit//2]+"…"+value[-(limit//2-1):]
    filename=box(name if compact else middle(name),"font-weight:550;font-size:12px")
    line=box(middle(status),"color:var(--quiet);font-size:11px")
    if not library and kind in progress:
        line+=box(box("",f"width:{0 if kind=='unknown' else progress[kind]*100}%;background:var(--ink)"),"height:3px;border-radius:2px;overflow:hidden;background:#8884;margin-top:3px")
    if kind in ("done","old","older"):
        links.append(("Drag "+name,None,"Existing file URL goes to the drop destination"))
    cells=icon("File")+box(("" if compact else filename)+line,column+"flex:1;min-width:0;gap:2px")+cells
    return box((filename if compact else "")+box(cells,"align-items:center;gap:4px;height:32px"),column+f"height:{56 if library else 48}px;padding:0 8px;justify-content:center;gap:2px")

def download_pop():
    _,items=lists[state]
    dest=("PrivateEmpty" if state in ("PrivateList","PrivateCancel") else None) if private else library_targets.get(state,"List"+state)
    label="Clear All" if private else "Open in Library"
    top=box("<b>Downloads</b>"+control(label,dest,label,center+"height:28px;color:var(--ink);"+("" if dest else "opacity:.45"),reason="No removable entries"),
            "align-items:center;justify-content:space-between;height:40px;padding:0 8px;font-size:12px")
    return box(top+"".join(download_row(k,False) for k in items.split()),floating+"bottom:50px;left:0;width:240px")+box("",at(18,642,14,14)+"background:var(--menu);transform:rotate(45deg);z-index:9")

def library_page():
    archive=s in ("Archive","EmptyArchive")
    rail=""
    for name in ("Archive","Downloads"):
        selected=archive==(name=="Archive")
        dest=("Earlier" if s=="Archive" else "Empty") if archive and not selected else None
        rail+=control(name,dest,icon(name,22)+name,center+column+"gap:8px;width:88px;height:80px;border-radius:11px;"+("background:white" if selected else ""),reason="Selected" if selected else "Archive in B")
    rail=box(rail,column+"width:113px;border-right:1px solid #8885;padding:46px 12px 0;gap:20px")
    query=dict(Filtered="bay.test",Cleared="bay.test",NoResults="lava").get(s,"")
    dest=dict(Library="Filtered",Filtered="Library",Cleared="Remaining",Compact="NoResults",NoResults="Compact").get(s)
    search=control("Clear search" if query else "Search Downloads",dest,text(query or ("Search Archived Tabs" if archive else "Search Downloads"))+("⊗" if query else ""),
        "height:24px;margin:8px;align-items:center;padding:0 8px;background:var(--field);border-radius:6px;font-size:13px;color:var(--quiet);"+(focus if query else ""),reason="Search shown in Library")
    page=box("<b>"+("Archive" if archive else "Downloads")+"</b>","height:32px;align-items:center;padding-left:8px")+search
    items=history[s][1].split()
    page+=box("".join(download_row(k,True) for k in items),column+"margin:0 8px") if items else box("No archived tabs" if archive else "No matching downloads" if query else "No downloads",center+"height:160px;color:var(--quiet)")
    clear=dict(Library="ActiveOnly",Filtered="Cleared",Compact="SmallActive",Earlier="AllClear",HistoryPaused="ListPaused",HistoryCancel="Empty").get(s)
    if any("remove" in records[k][2].split() for k in items):
        clear=clear or "Empty"
    label="Clear Shown" if query else "Clear Archive" if archive else "Clear All"
    footer=control("Back",history[s][0],icon("Back"),center+"width:32px;height:32px",True)+control(label,clear,label,center+"height:32px;font-size:13px;"+("" if clear else "opacity:.4"),reason="No removable entries")
    page+=box(footer,"margin:auto 8px 53px;justify-content:space-between")
    return rail+box(page,column+"flex:1;padding-top:46px;min-width:0")+box(lights(),"position:absolute;left:0;top:0")+dock()

decisions={
    "NotificationsBlocked":{"Notifications":"Block"},
    "NotificationsAllowed":{"Notifications":"Allow"},
    "BothBlocked":{"Camera":"Block","Notifications":"Block"},
    "CameraDenied":{"Camera":"Block","Notifications":"Allow"},
    "NotificationsDenied":{"Camera":"Allow","Notifications":"Block"},
    "BothAllowed":{"Camera":"Allow","Notifications":"Allow"},
    "TogetherBlocked":{"Camera":"Block","Microphone":"Block"},
    "TogetherAllowed":{"Camera":"Allow","Microphone":"Allow"}
}
for page_id,permissions in decisions.items():
    panel_id=page_id+"Panel"
    sites.add(panel_id)
    site_openers[page_id]=panel_id
    overlays[panel_id]=page_id
    if "Block" in permissions.values():
        blocked.add(page_id)

grid_actions=dict(Secure="FernPopup",DarkSecure="DarkPopup",PrivatePanel="PrivatePopup",Grid="GridPopup",PinGrid="PinMenu",PinnedGrid="UnpinMenu")

def extension_grid(key):
    items=""
    names=["Fern"] if key=="PrivatePanel" else ["Fern","Swell","Ridge","Sail","Day"]
    for i,name in enumerate(names):
        target=None if i else grid_actions[key]
        style=center+"position:relative;width:40px;height:40px;border-radius:8px;background:var(--field);"
        image=badge((i+2)%5)
        if target in ("PinMenu","UnpinMenu"):
            name+=" (right-click)"
        if target=="UnpinMenu":
            image+=box("●",at(2,1,10,10)+"color:var(--ink);font-size:9px")
        if name=="Swell":
            image+=box("3",at(25,23,13,13)+center+"background:#be4646;color:white;font:bold 9px system-ui;border-radius:4px")
        if name=="Day":
            style+="opacity:.36;"
        items+=control(name,target,image,style,reason="Unavailable on this site" if name=="Day" else "Run shown in Secure, context menu in Pin Grid")
    return box("Extensions"+box(items,"justify-content:space-between"),column+"gap:8px;font-size:11px;color:var(--quiet)")

def site_panel(key):
    region=dict(Tools="Region",FullTools="RegionFull",ToolHover="ToolPress",ToolFocus="Region").get(key)
    full=dict(Tools="CaptureAll",FullTools="Capturing",LargeTools="TooLarge",FailureTools="FailedCapture").get(key)
    tiles=""
    for label,glyph,dest in [("Screenshot a region","Region",region),("Capture the full page","Full",full)]:
        style=center+"width:111px;height:48px;border-radius:8px;background:var(--over);"
        if glyph=="Region":
            style+=dict(ToolHover="background:var(--press)",ToolFocus=focus,ToolPress="background:#8886").get(key,"")
        tiles+=control(label,dest,icon(glyph,22),style,reason="Capture paths shown in Tools and Full Tools")
    parts=box(tiles,"gap:8px")
    neutral=key in ("InternalPanel","FilePanel","OfflinePanel")
    rows=[(name,value,None) for name,value in decisions.get(overlays[key],{}).items()]
    if key in ("BlockedPanel","AllowedPanel","DefaultPanel","ManagedPanel","Rejected","AskPanel"):
        value=dict(AskPanel="Ask",AllowedPanel="Allow",DefaultPanel="Ask (default)").get(key,"Block")
        rows.append(("Camera",value,dict(BlockedPanel="CameraMenu",AllowedPanel="ResetMenu",Rejected="RejectedMenu").get(key)))
    if not neutral and key not in ("Warning","ErrorPanel"):
        rows.append(("Automatic picture-in-picture","Block" if key=="PictureBlock" else "Ask (default)","PictureMenu" if key=="Picture" else None))
    if rows:
        body=box("Permissions for "+host,"font-size:11px;color:var(--quiet);height:16px;align-items:center")
        for name,value,dest in rows:
            readonly=key=="ManagedPanel" and name=="Camera"
            choice=control(name,dest,value+("" if readonly else " ⌄"),center+"padding:0 5px;height:24px;border-radius:6px;background:var(--field);font-size:11px",
                           reason="Managed" if readonly else "Permission choices shown in Blocked Panel and Picture")
            body+=box(icon({"Notifications":"Bell","Camera":"Camera","Microphone":"Mic"}.get(name,"Launch"),14)+text(name)+choice,"align-items:center;height:24px;gap:4px;font-size:12px")
        parts+=box(body,column+"gap:8px")
    if key in grid_actions:
        parts+=extension_grid(key)
    elif key=="InternalPanel":
        parts+=box("Extensions cannot run on Ararat pages.","font-size:11px;color:var(--quiet)")
    label="No connection information" if neutral else "Not Secure" if key in ("Warning","ErrorPanel") else "Secure"
    fill=dict(Warning="#ff9f0a38",ErrorPanel="#ff453a38").get(key,"var(--over)")
    pill=control("Show certificate",dict(Secure="Certificate",ErrorPanel="BadCertificate").get(key),label,
        center+f"padding:0 5px;height:24px;border-radius:8px;background:{fill};font-size:{10 if neutral else 12}px",reason="No chain" if neutral or key=="Warning" else "System sheet shown in Secure")
    settings=control("All Site Settings…",None,"All Site Settings…",center+"height:24px;font-size:11px;color:var(--ink)",reason="Settings › Websites, specific origin if present, otherwise list (E)")
    parts+=box(pill+settings,"height:40px;align-items:center;justify-content:space-between;border-top:1px solid #8884")
    return box("",at(w-32,81,14,14)+"transform:rotate(45deg);background:var(--menu);z-index:9")+box(parts,
        floating+f"left:{w-155}px;top:88px;width:262px;padding:16px 16px 0;gap:16px;border-radius:8px")

def sheet(heading,body,buttons,width=360,top=10):
    x=w+(window_width-w-10-width)/2+(190 if s=="Split" else 0)
    return box(box("<b>"+heading+"</b>","font-size:15px")+body+box(buttons,"justify-content:flex-end;gap:8px"),
        floating+f"left:{x}px;top:{top}px;width:{width}px;padding:16px;gap:16px;font-size:13px;line-height:1.4")

def prompt():
    if s=="Confirm":
        return sheet("coast.test says","Keep the live chart open?",button("Cancel","Camera")+button("OK","Camera",primary=True))
    if s=="Auth":
        return sheet("Sign in","coast.test"+box("Username",input_style)+box("Password",input_style),button("Cancel","Unauthorized",True)+button("Sign in","Host"))
    rows=dict(Midi=["Control and reprogram your MIDI devices"],NextBlocked=["Show notifications"],Together=["Use your camera","Use your microphone"],Location=["Know your location"],
              Notifications=["Show notifications"],SecondRequest=["Show notifications"]).get(s,["Use your camera"])
    prefix=dict(Split="Split",NarrowPrompt="Narrow",LongOrigin="Long",Location="Location",Midi="Midi").get(s,"")
    closed="SplitAnswered" if s=="Split" else prefix+"Closed" if prefix else "Blocked" if s=="NextBlocked" else "Dismissed"
    deny,grant={
        "AnotherRequest":("NextBlocked","SecondRequest"),
        "NextBlocked":("BothBlocked","CameraDenied"),
        "SecondRequest":("NotificationsDenied","BothAllowed"),
        "Notifications":("NotificationsBlocked","NotificationsAllowed"),
        "Together":("TogetherBlocked","TogetherAllowed")
    }.get(s,(prefix+"Blocked",closed if prefix else "Allowed"))
    width=min(340,window_width-w-10)
    def choice(label,target,size):
        return control(label,target,label,center+f"width:{size}px;height:36px;border-radius:18px;font-size:13px;font-weight:500;"+
            ("border:1px solid #7199dc;color:#a4c6ff" if dark else "border:1px solid #adc6ff;color:#0658dc"))
    answers=choice("Block",deny,67)
    if s not in ("Notifications","SecondRequest","NextBlocked","Midi"):
        answers+=choice("Allow this time","Once" if s=="Camera" else grant,125)
    answers+=choice("Allow",grant,67)
    origin="http://127.0.0.1:63451" if s=="Location" else "http://127.0.0.1:63452" if s=="Midi" else host
    body=box("Site permissions","font-size:17px;font-weight:550;height:24px")
    body+=box(origin,"overflow-wrap:anywhere;display:block;margin:10px 0 20px;font-size:12px;line-height:16px")
    body+=box("<br>".join(rows),"display:block;line-height:18px;margin-bottom:16px")
    body+=box(answers,"justify-content:flex-end;gap:8px")
    body+=control("Dismiss (Esc)",closed,"","position:absolute;inset:0 0 66px;cursor:default",True)
    x=w+(window_width-w-10-width)/2+(190 if s=="Split" else 0)
    return box(body,floating+f"left:{x}px;top:10px;width:{width}px;padding:20px 20px 24px;border-radius:12px;font-size:13px;"+
        ("background:#303036" if dark else "background:white;color:#202124"))

input_style="padding:7px;background:var(--field);border:1px solid #8886;border-radius:6px"
def overlay():
    global locked
    key=state
    if key in lists:
        return download_pop()
    if key in sites:
        return site_panel(key)
    if key in ("CameraMenu","ResetMenu","RejectedMenu","PictureMenu"):
        if key=="PictureMenu":
            choices=[("✓ Ask",None),("Allow",None),("Block","PictureBlock")]
        elif key=="RejectedMenu":
            choices=[("Allow","Rejected"),("✓ Block",None),("Ask","Rejected"),("Reset","Rejected")]
        else:
            choices=[("Allow" if key=="CameraMenu" else "✓ Allow","AllowedPanel" if key=="CameraMenu" else None),
                     ("Block" if key=="ResetMenu" else "✓ Block","BlockedPanel" if key=="ResetMenu" else None),
                     ("Ask","AskPanel"),("Reset","DefaultPanel")]
        locked=True
        panel=site_panel(overlays[key])
        locked=False
        return panel+menu(choices,255,192,133)
    if key in ("Edit","DarkEdit"):
        return box(box("https://coast.test/atlas","background:#519eda55;padding:4px;border-radius:3px")+box("↵","margin-left:auto"),
                   floating+"top:167px;left:235px;width:530px;flex-direction:row;padding:18px;align-items:center;font-size:19px")
    if key in ("Languages","Restore","LanguageError","TranslationMenu","OriginalMenu"):
        choices=[("Translate to Japanese",dict(LanguageError="FailedTranslation",TranslationMenu="PlainTranslation").get(key,"Translating")),
                 ("Never offer for this site","HiddenOffer" if key=="Languages" else None)]
        if key in ("Restore","OriginalMenu"):
            choices.insert(0,("Show Original","Offers" if key=="Restore" else "Translation"))
        return menu(choices,137,81,208)
    if key in ("PinMenu","UnpinMenu"):
        locked=True
        panel=site_panel(overlays[key])
        locked=False
        pin=key=="PinMenu"
        return panel+menu([("Pin" if pin else "Unpin","PinnedGrid" if pin else "PinGrid"),("Manage Extension","Manage"),("Remove…","GridRemoval" if pin else "PinnedRemoval")],139,300)
    if key in ("InstallNotice","ShortcutNotice"):
        guidance=box("Find it in Site controls.")
        if key=="ShortcutNotice":
            guidance=box("Press ⌘⇧Y to use Fern.")+button("Manage Shortcuts…",None)
        return box(box(badge(2)+"Fern was added","gap:10px;font-weight:600")+guidance+button("OK","Installed",True),floating+"top:90px;left:12px;width:260px;gap:12px;padding:16px")
    if key=="SaveOffer":
        return sheet("Save password?",box("coast.test",input_style)+box("••••••••••",input_style),button("Never",None)+button("Save",None),300,86)
    if key in ("Popup","TilePopup","GridPopup","FernPopup","PrivatePopup","DarkPopup"):
        return box(box(badge(3 if key=="TilePopup" else 2)+("<b>Swell</b>" if key=="TilePopup" else "<b>Fern</b>"),"gap:8px;align-items:center")+box("Reading list · 3","color:var(--quiet)")+
                   box("Inlet survey<br>Coastal atlas<br>North buoy","display:block;line-height:2;border-top:1px solid #8885;padding-top:8px"),
                   floating+f"left:{8 if key=='TilePopup' else w-36 if key!='Popup' else 144}px;top:{126 if key=='TilePopup' else 80}px;width:240px;padding:16px;gap:14px")
    if key in ("ActionMenu","TileMenu","ManagedMenu","ThreeMenu"):
        tile=key in ("TileMenu","ThreeMenu")
        fixed=key=="ManagedMenu"
        return menu([("Unpin",None if fixed else "OverflowTwo" if key=="ThreeMenu" else "TileRemoved" if tile else "Unpinned"),("Manage Extension","Manage"),
                     ("Remove…",None if fixed else "ThreeRemoval" if key=="ThreeMenu" else "TileRemoval" if tile else "Removal")],42 if tile else 148,117 if tile else 78)
    if key in ("Removal","TileRemoval","ThreeRemoval","GridRemoval","PinnedRemoval","Install"):
        add=key=="Install"
        result="InstallNotice" if add else "OverflowTwo" if key=="ThreeRemoval" else "TileRemoved" if key=="TileRemoval" else "Removed"
        return sheet("Add Fern?" if add else "Remove Fern?",badge(2)+("Read and change your data on coast.test" if add else "Remove this extension from your browser?"),
                     button("Cancel",overlays[key],True)+button("Add extension" if add else "Remove",result,primary=True),350,174)
    if key in ("Certificate","BadCertificate","Details","BadDetails"):
        bad=key.startswith("Bad")
        details=key.endswith("Details")
        message="This certificate has expired" if bad else "This certificate is valid"
        detail=box(icon("Shield",38)+box("<b>"+host+"</b><br>Issued by Estuary Test CA<br>"+message,"display:block;line-height:1.7"),"gap:16px;align-items:center")
        if details:
            detail+=box("Common Name　　 "+host+"<br>Organization　　　 Estuary<br>Serial Number　　 04 32 A9","display:block;line-height:1.8;padding:12px;background:#8881")
        return sheet("Certificate",detail,button("Hide Details" if details else "Show Details",("Bad" if bad else "")+("Certificate" if details else "Details"),details)+button("OK",s,True,True),400)
    if key=="Leave":
        return sheet("Leave site?","Changes you made may not be saved.",button("Cancel","Unsaved",True)+button("Leave","ClosedTab"),360,225)
    if key=="Save":
        return sheet("Save",box("Save As　　 cliffs.zip",input_style)+box("Where　　 Downloads　⌄",input_style),button("Cancel","Ask",True)+button("Save","Flight",primary=True))
    raise ValueError(key)

def sidebar():
    content=header()
    if not private:
        tiles="".join(control("Favourite "+str(i+1),None,badge(i),center+f"width:{(w-8)/favorite_columns(w)-8}px;height:47px;background:var(--tile);border-radius:11px") for i in range(favorite_columns(w)))
        content+=box(tiles,"gap:8px;margin:0 8px 8px")
    content+=box(icon("Mask" if private else "Wave")+("Private" if private else "Coast")+icon("Down",12),
                 "padding:0 16px;gap:8px;font-weight:600;height:36px;align-items:center")
    if not private:
        content+=box(icon("Folder")+"Field notes","margin:0 16px;height:41px;align-items:center;gap:12px")
        content+=box(box("","height:1px;background:#8885;flex:1")+"Clear","margin:6px 16px;gap:8px;align-items:center;font-size:12px;color:var(--quiet)")
    content+=control("New Tab",None,icon("Add")+"New Tab","height:41px;align-items:center;gap:12px;margin:0 16px;color:var(--quiet)")
    for i,label in enumerate([page_title,"Reef survey"]):
        if s=="ClosedTab" and not i:
            continue
        selected=s!="NoTab" and (s in ("OtherTab","ClosedTab"))==bool(i)
        target="Confirm" if s=="OtherTab" and not i else "OtherTab" if s=="Confirm" and i else None
        close=control("Close North Inlet","Leave",icon("Stop",13),square) if s=="Unsaved" and not i else ""
        content+=control(label,target,badge(i)+text(label)+close,f"height:{FILL}px;align-items:center;gap:10px;padding:0 8px;margin:{(PITCH-FILL)/2}px 8px;border-radius:{R}px;"+
                         ("background:var(--selected);box-shadow:var(--shadow)" if selected else ""),reason="Switching tabs shown in Confirm")
    return box(content+dock(),column+f"width:{w}px;height:100%;position:relative")

def article(kind,width):
    if kind in ("NoTab","Pending","Blank","NewTab"):
        return box("New Tab　⌘T　　　 Open Library　⌘⇧L" if kind=="NoTab" else "",center+"flex:1;color:var(--quiet)")
    if kind=="Unauthorized":
        return box("401 Unauthorized",center+"flex:1;font-size:22px")
    if kind in ("Offline","Retry","Bad"):
        return box(icon("Warning",34)+box("Your connection is not private" if kind=="Bad" else "This site can’t be reached","font-size:21px;font-weight:600")+
                   host+button("Try Again","Retry" if kind=="Offline" else None)+("NET::ERR_CERT_DATE_INVALID" if kind=="Bad" else "ERR_NAME_NOT_RESOLVED"),
                   column+center+"flex:1;gap:16px;font-size:13px")
    if kind in ("Internal","LongInternal","Manage","PrivateInternal","Data","File","LongFile"):
        return box(icon("File" if kind in ("File","LongFile") else "Globe",28)+page_title+box("Example document","font-size:13px;color:var(--quiet)"),column+center+"gap:12px;flex:1;font-size:22px")
    translated=kind in ("Translated","PlainTranslation")
    reef=kind in ("OtherTab","ClosedTab")
    compact=width<420
    heading="北の入り江" if translated else "Reef survey" if reef else "North Inlet"
    subtitle="観測記録　／　12月" if translated else "FIELD LOG　 /　 DECEMBER"
    hero=f'<svg aria-hidden="true" viewBox="0 0 640 210" preserveAspectRatio="xMidYMid slice" width="100%" height="210" style="border-radius:9px"><rect width="640" height="210" fill="#cfdfda"/><circle cx="430" cy="65" r="32" fill="#ffedbf"/><path d="M0 50L140 88 187 120 265 98 355 132 488 94 640 63V210H0" fill="#8badaa"/><path d="M0 90L120 106 238 153H640V210H0" fill="#517d80"/><path d="M0 148Q200 125 295 162T640 134V210H0" fill="#326268"/><path d="M260 170h100m50 8h56M60 161h84m288 28h110" stroke="#bfd9cd" stroke-width="2"/></svg>'
    body=box(subtitle,"font-size:10px;letter-spacing:2px;font-weight:650;color:var(--quiet)")+box(heading,f"font:500 {28 if compact else 46}px Georgia,serif")+hero
    body+=box("波高と海面水温" if translated else "Wave height and sea temperature","font:500 21px Georgia,serif")
    for label,value in [("Station","N-07"),("Swell","1.4 m"),("Water","12.6 °C")]:
        body+=box(label+box(value,"margin-left:auto;font-variant-numeric:tabular-nums"),"padding-top:8px;border-top:1px solid #8884;font-size:13px")
    dest=dict(Start="Flight",Ask="Save",Unknown="Indeterminate",Store="Install").get(kind)
    if kind in ("Store","Installed"):
        body=box(badge(2)+"Fern","font-size:26px;align-items:center;gap:14px")+"Save field notes to your reading list."
    if dest or group in ("Track a transfer","Private transfers","Search downloads","Open the full history"):
        label="Add extension" if kind=="Store" else "Extension added" if kind=="Installed" else "Download cliffs.zip"
        body+=box(button(label,dest,primary=True),"margin-top:6px")
    return box(body,column+f"padding:{34 if compact else 50}px {18 if compact else 54}px;gap:15px;flex:1;min-width:0")

def page():
    split=s in ("Split","Waiting","SplitAnswered","SplitBlocked")
    width=(window_width-w-10-(10 if split else 0))/(2 if split else 1)
    body=""
    for i in range(2 if split else 1):
        active=not split or i==int(s!="Waiting")
        pane=article("OtherTab" if split and not i else s,width)
        if s=="Waiting" and i:
            pane=control("Focus requesting pane","Split",pane,"flex:1;min-width:0")
        if s in prompts and active:
            pane+=box("",f"position:absolute;inset:0;background:rgba(0,0,0,{.25 if dark else .06})")
        if s in ("Region","RegionFull","Selection","SelectionFull"):
            full=s.endswith("Full")
            selected=s.startswith("Selection")
            target=("FullToast" if full else "Screenshot") if selected else ("SelectionFull" if full else "Selection")
            pane+=control("Cancel (Esc)","FullCapture" if full else "Capture","","position:absolute;inset:0;background:#0004",True)
            pane+=control("Release" if selected else "Drag to select",target,"" if selected else "＋",at(52,162,width-104,200)+center+
                          ("border:2px solid white;background:#fff2" if selected else "font-size:28px;color:white"))
        if s in ("Peek","PeekToast"):
            pane+=box(box("Tide tables","font:28px Georgia")+box("Reef survey　／　12 December","color:var(--quiet)"),floating+"inset:72px;gap:20px;padding:32px")
        ring="box-shadow:inset 0 0 0 2px var(--ink);" if split and active else ""
        body+=box(pane,f"position:relative;overflow:hidden;width:{width}px;height:680px;border-radius:11px;background:var(--paper);{ring}")
    return box(body,"padding:10px 10px 10px 0;gap:10px")

toasts=dict(Copied="Link copied",DarkCopied="Link copied",Screenshot="Screenshot copied",FullToast="Screenshot copied",AllToast="Screenshot copied",
    LargeError="The page is too large to capture",FailureToast="The page couldn't be captured",PeekToast="Open Peek as a tab to use extensions")

def render():
    global s,locked,w,dark,host,private,page_title,window_width
    s=state
    while s in overlays:
        s=overlays[s]
    locked=state in overlays or state in auto
    window_width=600 if s.startswith("Small") or s in ("Compact","NoResults") else 570 if s in ("NarrowPrompt","NarrowBlocked","NarrowClosed") else 1000
    w=min(417,window_width-250) if s in history else 199 if s in ("OverflowTwo","OverflowThree","TileContext","TileRemoved") else 173 if s in ("OverflowOne","Wrapped") else 164 if s=="Narrow" else 240
    private=s in private_states
    dark=private or s.startswith("Dark") or s.startswith("Location")
    source="Midi" if s.startswith("Midi") else "Location" if s.startswith("Location") else "LongOrigin" if s in ("LongClosed","LongBlocked") else s
    host="" if s in ("NoTab","Pending","Blank","NewTab") else url_examples.get(source,"coast.test")
    page_title=dict(Internal="History",PrivateInternal="Settings",LongInternal="Notifications",Manage="Manage Fern",File=host,LongFile=host,
        Data="Local data",Store="Fern",Installed="Fern",OtherTab="North Inlet",Bad="storm.test",Offline="lost.test").get(s,"North Inlet" if host else "New Tab")
    bg=DARK if dark else "#c0d9d7"
    theme=f"--panel:{bg};--ink:{'#8fd3d7' if dark else TEAL};--shadow:0 1px 2px #0001;"
    theme+=("--quiet:#c3beca;--menu:#37343d;--field:#ffffff1a;--tile:#ffffff14;--selected:#ffffff32;--over:#ffffff14;--press:#ffffff32;--paper:#202829;color:#ebebeb;" if dark else "--quiet:#435158;--menu:#f4f5f6;--field:#ffffff8c;--tile:#00000014;--selected:white;--over:#0000000f;--press:#0000001f;--paper:#fcfcfa;color:#1d1d1f;")
    body=(box(library_page(),f"width:{w}px;position:relative") if s in history else sidebar())+page()
    if s in prompts:
        body+=prompt()
    resize=dict(Three="OverflowThree",OverflowTwo="Two",Two="OverflowTwo",Wrapped="WideFive",WideFive="Wrapped")
    if s in resize:
        body+=control("Drag sidebar edge",resize[s],"",at(w-5,90,10,560)+"cursor:col-resize",s in ("Two","WideFive"))
    if state=="Camera":
        body+="""<script>document.addEventListener("keydown",event=>{
            if(event.key!=="Escape")return
            const frame=document.getElementById(location.hash.slice(1))
            const escape=frame?.querySelector('a[aria-label="Dismiss (Esc)"],a[aria-label="Cancel (Esc)"]')
            if(escape){event.preventDefault();escape.click()}
        })</script>"""
    if s=="Tooltip":
        body+=box("Site controls",floating+"left:169px;top:85px;padding:5px 8px;font-size:12px;border-radius:5px;pointer-events:none")
    if s in ("FailedTranslation","Translating"):
        body+=box("Translation failed" if s=="FailedTranslation" else "Translating page",floating+"left:120px;top:86px;padding:6px;font-size:12px")
    if s in toasts:
        body+=box(box(toasts[s],"padding:12px 18px;border-radius:12px;background:#222d30;color:white"),at(w,610,window_width-w-10,60)+center+"z-index:9;pointer-events:none")
    if s=="Flight":
        body+=box(icon("File",20),at(143,512,24,24)+center+"transform:rotate(-15deg);background:white;color:var(--ink);box-shadow:0 6px 18px #0003;border-radius:10px")
    locked=False
    if state in overlays:
        modal=state in ("Certificate","BadCertificate","Details","BadDetails","Install","GridRemoval","PinnedRemoval","Removal","TileRemoval","ThreeRemoval","Leave","Save")
        if modal:
            body+=box("","position:absolute;inset:0;background:#0002;z-index:6")
        elif state not in auto:
            body+=control("Dismiss",overlays[state],"","position:absolute;inset:0;z-index:6",True)
        locked=state in auto
        body+=overlay()
        locked=False
    if state in auto:
        body+=control("(by itself)",auto[state],"","position:absolute;inset:0;z-index:20")
    window=box(body,theme+f"position:relative;width:{window_width}px;height:700px;overflow:hidden;background:var(--panel);font-size:14px","proto")
    return box(window,"width:1000px;height:700px;background:#e8eded;justify-content:center")

for group,grid in flows:
    for line in grid:
        for state in line:
            links=[]
            m.screen(state,title(state),render(),links)

captions={k:group+" › "+m.screens[k][0] for group,grid in flows for row in grid for k in row}
documents=[]
for filename in ("spec.md","spec.ja.md"):
    content=(Path(__file__).resolve().parents[1]/filename).read_text()
    starts=re.findall(r"\[mock\]\(mock/index.html#(\w+)\)",content)
    answers=re.findall(r"\[([^\]]+)\]\(mock/index.html#(\w+)\)",content.split("## Screen decisions")[1])
    assert re.findall(r"^\| (SQ-\d+) \|",content,re.M)==[f"SQ-{i}" for i in range(1,8)]
    assert all(captions[key]==label for label,key in answers)
    documents.append((starts,answers))
assert documents[0]==documents[1]
for key,target in unseen.items():
    assert 'class="result-dot"' in m.screens[key][1]
    for after in (target,overlays[target],"Previous","PausedDock","CancelledDock"):
        assert 'class="result-dot"' not in m.screens[after][1]
seen=set(starts)
for _ in m.screens:
    seen.update(t[1][1:] for k in list(seen) for t in m.screens[k][2] if t[1])
assert seen==set(m.screens),set(m.screens)-seen
for key,choices in decisions.items():
    body=m.screens[key+"Panel"][1]
    for name in ("Camera","Microphone","Notifications"):
        assert (">"+name+"<" in body)==(name in choices)
    assert ("#f44040" in body)==("Block" in choices.values())
for key in prompts-{"Auth","Confirm"}:
    targets={label:target for label,target,*_ in m.screens[key][2]}
    assert targets["Block"] and targets["Dismiss (Esc)"] and targets["Allow"]
for key,opener in overlays.items():
    for label,target,*_ in m.screens[key][2]:
        if label=="Dismiss":
            assert target=="#"+opener
assert not any(label=="Clear All" and target for label,target,*_ in m.screens["ListUnsafe"][2])
m.build(flows,__file__)
