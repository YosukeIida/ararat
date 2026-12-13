import re, sys
from pathlib import Path

sys.path.insert(
    0,
    str(
        next(p for p in Path(__file__).resolve().parents if (p / ".specify").is_dir())
        / ".specify/extensions/screen-flow/scripts/python"
    ),
)
from screen_flow import Mock

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from mock_components import (
    ABOUT_VERSION, SETTINGS_CSS, UPDATE_READY, box, settings_about, settings_action as action,
    settings_card as card, settings_header, settings_rail, settings_row as row,
    settings_toggle as toggle, settings_window,
)
from mock_tokens import FONT, SETTINGS_METRICS as metrics, SETTINGS_TOKENS, TEAL, TOKENS, metric
from html import escape, unescape

feature = Path(__file__).resolve().parents[1]
width = int(metric("defaultWidth"))
tokens = {key: items + SETTINGS_TOKENS[key] for key, items in TOKENS.items()}
css = SETTINGS_CSS + "figure:target>div:has(>.e){zoom:1.7;flex-shrink:0}"
m = Mock(
    "settings",
    "Ararat Settings",
    dict(canvas="#eef2f2", fg="#202626", muted="#526163", accent=TEAL, border="#c4cecf"),
    FONT,
    css,
    "2026-12-13T15:00:00Z",
    size=(760, 540),
)

flows = []
drawings = {}
owners = {}
rails = {}
headers = {}
parts = {}


def flow(title, *rows):
    grid = [[None if k == "-" else k for k in row.split()] for row in rows]
    width = max(map(len, grid))
    flows.append((title, [r + [None] * (width - len(r)) for r in grid]))


def heading(text):
    return f'<div class="heading">{text}</div>'


def error(text):
    return f'<div class="error">{text}</div>'


def pick(text, dest):
    return action(text + "　⌄", dest)


def buttons(*parts):
    return '<div data-name="Actions" class="actions">' + "".join(parts) + "</div>"


def field(text, dest):
    return action(text, dest, "field")


def screen(
    k,
    title,
    pane,
    body,
    *,
    back="",
    forward="",
    hero=None,
    sub=None,
    dark=False,
    scroll="",
    query="",
    result="",
    compact=False,
):
    if k == "Search":
        search = (
            '<div class="find" style="display:flex">'
            + action("⌕　width", "NoMatch", "", "Type widthz")
            + '<span class="label"></span>'
            + action("×", "~General", "", "Clear search")
            + "</div>"
        )
    else:
        search = action(
            "⌕　" + (query or "Search"),
            "~Cleared"
            if query and k == "Hit"
            else "~General"
            if query
            else "Search"
            if k == "General"
            else "!Start the width search in General. Searching retains the current detail.",
            "find",
            "Clear search" if query else "Search settings",
        )
    previous = (
        "~" + back
        if back
        else ""
        if k == "FirstSpaces"
        else "!Back returns to the previous page in this window. Rail entry varies."
    )
    rails[k] = settings_rail(pane, search, result if query else None)
    headers[k] = settings_header(pane, previous, forward, hero, sub)
    edge = action("<i></i>", scroll, "edge", "Scroll") if scroll else ""
    parts[k] = f'<div class="{"compact" if compact else ""}">{body}</div>'
    drawings[k] = settings_window(rails[k], headers[k], parts[k], edge, dark)
    register(k, title, drawings[k])


def links_for(k, html):
    links = []
    for tag in re.findall(r'<(?:a|span) [^>]+aria-label="[^"]*"[^>]*>', html):
        attr = dict(re.findall(r'([\w-]+)="([^"]*)"', tag))
        name = unescape(attr["aria-label"])
        if "href" in attr:
            links.append((name, attr["href"]) + (("back",) if attr["data-back"] == "1" else ()))
        elif attr.get("data-note"):
            links.append((name, None, unescape(attr["data-note"])))
    if k == "FillAuth":
        links.append(
            ("Device authentication fails", None, "Keep the previous setting. See Fill authentication refused.")
        )
    if 'class="rail"' in html and 'class="modal' not in html and 'class="hot busy"' not in html:
        links.append(("Window controls and ⌘W", None, "macOS selects the next window"))
    return links


def register(k, title, html):
    m.screen(k, title, html, links_for(k, html))


def inert(html):
    return re.sub(
        r'<a class="hot ([^"]*)"[^>]*>', r'<span class="idle \1">', re.sub(r' data-note="[^"]*"', "", html)
    ).replace("</a>", "</span>")


def overlay(k, title, owner, body, top=0):
    owners[k] = owner
    shade = action("", "~" + owner, "veil", "Dismiss")
    parts[k] = f'<div class="modal {"menu" if top else ""}" style="top:{top if top else 260}px">{body}</div>'
    drawings[k] = inert(drawings[owner])[:-6] + shade + parts[k] + "</div>"
    register(k, title, drawings[k])


def menu(k, title, owner, items, top=180):
    overlay(
        k,
        title,
        owner,
        "".join(action(label, target, "choice" if target else "choice disabled") for label, target in items),
        top,
    )


def confirm(k, title, owner, question, note, yes, target):
    overlay(
        k,
        title,
        owner,
        f"<strong>{question}</strong>{note}"
        + buttons(action("Cancel", "~" + owner, "btn primary"), action(yes, target, "btn danger")),
    )


def advance(k, target):
    title = m.screens[k][0]
    html = inert(drawings[k])[:-6] + action("", target, "busy", "(by itself)") + "</div>"
    m.screens[k] = (title, html, links_for(k, html))


other = "!Another value or edit uses the same control. Play shows a fixed example."
system = "!Opens a system or browser surface outside Settings"

flow(
    "Find a setting",
    "General Search Hit Cleared",
    "Default NoMatch",
    "Startup NewWindow",
    "Suggestions Downloads Ask",
    "Quiet Peek CrossSite",
)


def general(k):
    return (
        card(
            row(
                "Default browser",
                "" if k == "Default" else action("Make Default", "Default"),
                "Ararat is your default browser" if k == "Default" else "Ararat opens links from other apps",
            )
        )
        + card(
            row(
                "When Ararat opens",
                pick(
                    "Open a new window" if k == "NewWindow" else "Restore windows and tabs",
                    "Startup" if k == "General" else other,
                ),
            ),
            toggle("Warn before quitting", k != "Quiet", "Quiet" if k == "General" else other),
        )
        + card(
            toggle(
                "Show search suggestions",
                k == "Suggestions",
                "Suggestions" if k == "General" else other,
                "Sends typed searches to your default search engine.",
            )
        )
        + card(
            row(
                "Import from Arc",
                action("Import…", "!Continue in the import flow, including the Passwords checkbox"),
                "Bring your spaces, pinned and unpinned tabs, folders, favourites, and profile names.",
            )
        )
    )


for k, t in [
    ("Quiet", "Quit warning off"),
    ("General", "General"),
    ("Default", "Already default"),
    ("NewWindow", "Open a new window"),
    ("Suggestions", "Suggestions enabled"),
]:
    screen(k, t, "General", general(k), scroll="Downloads", back="Space" if k == "General" else "")
menu(
    "Startup",
    "Startup choices",
    "General",
    [("✓ Restore windows and tabs", "~General"), ("Open a new window", "NewWindow")],
    250,
)
for k, t in [
    ("Downloads", "Links and downloads"),
    ("Ask", "Ask for each file"),
    ("Peek", "Shift-click off"),
    ("CrossSite", "Automatic Peek off"),
]:
    screen(
        k,
        t,
        "General",
        heading("Links")
        + card(
            toggle("Open links in Peek with Shift-click", k != "Peek", "Peek" if k == "Downloads" else other),
            toggle(
                "Open cross-site links in Peek",
                k != "CrossSite",
                "CrossSite" if k == "Downloads" else other,
                "Links from pinned tabs and Favorites.",
            ),
        )
        + heading("Downloads")
        + card(
            row("⇩　Downloads", action("Choose…", system)),
            toggle(
                "Ask where to save each file",
                k == "Ask",
                "Ask" if k == "Downloads" else other,
                "Private windows always save to the folder above.",
            ),
        ),
        hero="",
        scroll="~General",
    )
results = heading("Tabs") + action("Sidebar width", "Hit", "nav selected")
screen("Search", "First result selected", "General", general("Search"), query="width　×", result=results)
screen(
    "NoMatch",
    "No matching settings",
    "General",
    general("NoMatch"),
    query="widthz　×",
    result=heading("No matching settings"),
)


def tabs(k):
    return card(
        row(
            "Sidebar width",
            action("Reset to default", "Reset" if k == "Tabs" else other),
            f"Reset the sidebar to its default width of {width} pt.",
            k in ("Hit", "Cleared"),
        )
    ) + card(
        row(
            "Archive Today's tabs after",
            pick("7 days" if k == "Week" else "12 hours", "Intervals" if k == "Tabs" else other),
            "Idle tabs in Studio move to the Archive.",
        )
    )


screen(
    "Hit",
    "Highlighted width",
    "Tabs",
    tabs("Hit"),
    query="width　×",
    result=heading("Tabs") + action("Sidebar width", "", "nav selected"),
    back="General",
)
screen("Cleared", "Highlight after clearing", "Tabs", tabs("Cleared"), back="Previous")
screen("Tabs", "Tabs", "Tabs", tabs("Tabs"), back="Previous")
flow("Adjust tabs", "Tabs Intervals Week", "Reset", "Previous")
screen("Previous", "Back to General", "General", general("Previous"), forward="Tabs")
screen("Reset", "Sidebar restored to 173 pt", "Tabs", tabs("Reset"))
screen("Week", "Archive after seven days", "Tabs", tabs("Week"))
menu(
    "Intervals",
    "Archive interval",
    "Tabs",
    [("✓ 12 hours", "~Tabs"), ("24 hours", other), ("7 days", "Week"), ("30 days", other)],
    263,
)

flow("Change appearance", "Appearance Dark", "Light Hidden", "Look Hints")
for k, t in [
    ("Appearance", "System theme"),
    ("Dark", "Dark theme"),
    ("Light", "Light theme"),
    ("Hidden", "New Tab hidden"),
    ("Hints", "Tooltips off"),
]:
    themes = "".join(
        action(s, "" if k == v else v, "btn" + (" primary" if k == v else ""))
        for s, v in [("System", "Appearance"), ("Light", "Light"), ("Dark", "Dark")]
    )
    screen(
        k,
        t,
        "Appearance",
        card(
            row("Theme", themes, "Pages and settings follow it; a space’s Look can override the sidebar"),
            row(
                "Look",
                action("›", "Look" if k == "Appearance" else other, "", "Customize each space in Spaces"),
                "Customize each space in Spaces",
            ),
        )
        + heading("Sidebar")
        + card(
            toggle(
                "New Tab row",
                k != "Hidden",
                "Hidden" if k in ("Light", "Appearance") else other,
                "Show “New Tab” under Today",
            ),
            toggle(
                "Tooltips", k != "Hints", "Hints" if k == "Appearance" else other, "Show a row’s full title on hover"
            ),
        ),
        dark=k == "Dark",
    )
flow(
    "Manage spaces",
    "Spaces Space Work",
    "Reversed Invalid",
    "Reordered DeleteSpace Last",
    "AfterDelete Protected",
    "FirstSpaces Managed ManagedHarbor",
    "- - ManagedGrove",
)


def spaces(k):
    names = ["Harbor", "Grove"] if k != "AfterDelete" else ["Grove"]
    destinations = {"Harbor": "Space", "Grove": "Last" if k == "AfterDelete" else "Work"}
    if k == "Managed":
        destinations = {name: "Managed" + name for name in names}
    if k == "Reordered":
        names.reverse()
    return card(
        *(
            row(
                action("☰", "Reordered" if k == "Spaces" and n == 1 else other, "", "Drag " + s)
                + f'　<span class="tile">{s[0]}</span>　'
                + s,
                f'<span style="width:{metrics["spaceCountColumn"]}px;text-align:right">{7 if s == "Harbor" else 3} tabs</span>'
                f'<span style="width:{metrics["spaceKeysColumn"]}px;text-align:right">⌃ {n}</span>'
                + action("›", destinations[s], "", s),
            )
            for n, s in enumerate(names, 1)
        )
    ) + card(
        row(
            "Scroll sideways to switch spaces",
            action("Natural", "Spaces" if k == "Reversed" else "", "btn" + ("" if k == "Reversed" else " primary"))
            + action(
                "Reversed", "Reversed" if k != "Reversed" else "", "btn" + (" primary" if k == "Reversed" else "")
            ),
            "Reversed: scrolling right shows the space on the left",
        )
    )


for k, t in [
    ("FirstSpaces", "Initial space list"),
    ("Managed", "Manage Spaces from Profiles"),
    ("Spaces", "Spaces"),
    ("Reversed", "Reversed scrolling"),
    ("Reordered", "Grove first"),
    ("AfterDelete", "Deleted space removed"),
]:
    screen(
        k,
        t,
        "Spaces",
        spaces(k),
        compact=True,
        back="Profiles" if k == "Managed" else "",
        forward="Space" if k == "FirstSpaces" else "",
    )
for k, t in [
    ("Space", "Harbor"),
    ("Work", "Next space"),
    ("ManagedHarbor", "Harbor from Manage Spaces"),
    ("ManagedGrove", "Grove from Manage Spaces"),
    ("Look", "Look highlighted"),
    ("Last", "Last remaining space"),
    ("Invalid", "Empty name refused"),
    ("Protected", "Needed by profile deletion"),
]:
    name = "Grove" if k in ("Work", "ManagedGrove", "Last") else "Harbor"
    previous = "Space" if k in ("Work", "ManagedGrove") else ""
    following = "Work" if name == "Harbor" else ""
    pager = (
        '<div class="actions pages">'
        + action("‹", previous, "" if previous else "disabled", "Previous space")
        + (
            "●"
            if k == "Last"
            else action("●" if name == "Harbor" else "○", previous, "", "Harbor")
            + action("●" if name == "Grove" else "○", following, "", "Grove")
        )
        + action("›", following, "" if following else "disabled", "Next space")
        + "</div>"
    )
    body = (
        pager
        + card(row("Name", field(name, "Invalid" if k == "Space" else other), "This space"))
        + card(row("Icon", field(name[0], system) + action("Clear", other), "Choose one character · This space"))
        + card(
            row(
                "Look",
                action('<span class="tile">◒</span>', "!Look editor belongs to F", "", "Colour and texture"),
                "Colour and texture · This space",
                k == "Look",
            )
        )
        + card(row("Profile", "Studio", "Read-only · This space"))
    )
    body += card(
        row(
            "Delete Space",
            action(
                "Delete Space",
                "DeleteSpace" if k == "Space" else "" if k == "Last" else other,
                "btn danger" + (" disabled" if k == "Last" else ""),
            ),
            "The last space cannot be deleted." if k == "Last" else "Move pinned and Today tabs to the Archive.",
        )
    )
    if k in ("Invalid", "Protected"):
        body += error("Enter a space name." if k == "Invalid" else "This space is needed to finish deleting a profile.")
    screen(
        k,
        t,
        "Spaces",
        '<div class="spacecards">' + body + "</div>",
        hero=name,
        sub=("7" if name == "Harbor" else "3") + " tabs · Studio",
        back={
            "Look": "Appearance",
            "Last": "AfterDelete",
            "Work": "Space",
            "Space": "FirstSpaces",
            "ManagedHarbor": "Managed",
            "ManagedGrove": "Managed",
        }.get(k, "Spaces"),
        compact=True,
    )
confirm(
    "DeleteSpace",
    "Confirm deletion",
    "Space",
    "Delete Space?",
    "Its favorites, pinned tabs, and Today tabs will move to the Archive. This cannot be undone.",
    "Delete Space",
    "AfterDelete",
)

flow(
    "Manage profiles",
    "Profiles Rename Renamed",
    "Engine Chosen",
    "LoadingEngine EngineError NoEngine",
    "NewSpace Named Created",
    "Unused DeleteProfile Preparing Waiting Closing Deleting Deleted",
    "- DeleteFailed - Cancelling Cancelled",
    "- Blocked - - Kept",
    "LastProfile",
)
for k, t in [
    ("Profiles", "Profiles"),
    ("Rename", "Name draft"),
    ("Renamed", "Name saved"),
    ("Chosen", "Engine changed"),
    ("LoadingEngine", "Loading search engines"),
    ("NoEngine", "No search engines available"),
    ("EngineError", "Change refused"),
    ("Created", "New space added"),
    ("LastProfile", "Last regular profile"),
]:
    name = "Desk" if k in ("Rename", "Renamed") else "Studio"
    engine = (
        "Loading search engines"
        if k == "LoadingEngine"
        else "Unavailable"
        if k == "NoEngine"
        else pick("Bing" if k == "Chosen" else "Google", "Engine" if k == "Profiles" else other)
    )
    text = "Spaces in this profile (2): Harbor, Grove"
    manage = action("Manage Spaces", "Managed" if k == "Profiles" else "!Back returns to this profile state", "") + (
        "　" + action("New Space in profile…", "NewSpace" if k == "Profiles" else other, "")
        if k != "LastProfile"
        else ""
    )
    body = heading(name) + card(
        row(
            "Profile name",
            field(name, "Rename" if k == "Profiles" else other)
            + action("Save", "Renamed" if k == "Rename" else "", "btn" if k == "Rename" else "btn disabled"),
        ),
        row("Default search engine", engine),
        row(
            ("This is the last regular profile.<br>" if k == "LastProfile" else "") + text + "<br>" + manage,
            action("Delete Profile…", "", "btn disabled"),
        ),
    )
    if k == "EngineError":
        body += error("Could not change the default search engine.")
    if k != "LastProfile":
        body += heading("Alpine") + (card(row("Spaces in this profile (1): Fern")) if k == "Created" else "")
    screen(k, t, "Profiles", body, scroll="Unused" if k == "Profiles" else "")
for k, t in [("NewSpace", "New space in profile"), ("Named", "Ready to create")]:
    overlay(
        k,
        t,
        "Profiles",
        "<strong>New Space in profile</strong>"
        + row("Profile", pick("Alpine", other))
        + row("Space name", field("Fern" if k == "Named" else "Space name", "Named" if k == "NewSpace" else other))
        + buttons(
            action("Cancel", "~Profiles"),
            action(
                "Create Space", "Created" if k == "Named" else "", "btn primary" if k == "Named" else "btn disabled"
            ),
        ),
    )
statuses = {
    "Unused": ("Profile without spaces", "", "", ""),
    "Preparing": ("Preparing", "Preparing to delete the profile…", "Cancel", "Cancelled"),
    "Waiting": ("Waiting for downloads", "Waiting for this profile’s downloads to finish…", "Cancel", "Cancelled"),
    "Closing": (
        "Waiting for pages",
        "Waiting for pages to close. Choosing to stay on a page cancels profile deletion.",
        "Cancel",
        "Cancelled",
    ),
    "Deleting": ("Deleting", "Deleting the profile…", "", "Deleted"),
    "Deleted": ("Deleted", "Profile deleted.", "", ""),
    "DeleteFailed": (
        "Retry available",
        "Could not delete the profile. Close the profile and try again.",
        "Retry",
        "Deleting",
    ),
    "Blocked": (
        "Pending deletion",
        "Profile unavailable. Choose Cancel Deletion to clear this pending deletion.",
        "Cancel Deletion",
        "Cancelling",
    ),
    "Cancelling": ("Cancelling", "Canceling profile deletion…", "", "Kept"),
    "Cancelled": ("Cancelled", "Profile deletion was canceled. No profile data was deleted.", "", ""),
    "Kept": (
        "Remaining data retained",
        "Profile deletion was canceled. The profile and its remaining data were kept.",
        "",
        "",
    ),
}
for k, (title, msg, cta, dest) in statuses.items():
    continuation = {"Preparing": "Waiting", "Waiting": "Closing", "Closing": "Deleting"}.get(k)
    text = action("◌　" + msg, continuation, "", "(by itself)") if continuation else msg
    body = card(row(text, action(cta, dest) if cta else "")) if msg else ""
    if k != "Deleted":
        body += heading("Alpine") + card(
            row("Profile name", field("Alpine", other) + action("Save", "", "btn disabled")),
            row("Default search engine", pick("DuckDuckGo", other)),
            row(
                "",
                action(
                    "Delete Profile…",
                    "DeleteProfile" if k == "Unused" else "",
                    "btn danger" if k == "Unused" else "btn disabled",
                ),
            ),
        )
    screen(k, title, "Profiles", body, hero="", scroll="~Profiles" if k == "Unused" else "")
    if dest and not cta:
        advance(k, dest)
confirm(
    "DeleteProfile",
    "Delete Alpine",
    "Unused",
    "Delete profile ‘Alpine’ from this Mac?",
    "This deletes the profile’s history, passwords, cookies and site data, extensions and settings, and download history.<br>Air Traffic Control: 1 rule owned by or targeting this profile will be deleted. Archived tabs move to a remaining profile’s Archive.<br><br>Its tabs, Little Window and private windows will close. Saved files stay. This cannot be undone.",
    "Delete Profile",
    "Preparing",
)

menu(
    "Engine",
    "Default search engine",
    "Profiles",
    [("✓ Google", "~Profiles"), ("Bing", "Chosen"), ("DuckDuckGo", other)],
    235,
)
flow(
    "Route external links",
    "NoRoutes Air Routed Tested",
    "- Destination DefaultDest Fallback",
    "- Match Exact",
    "- DefaultMenu AirError",
    "- FromLittle",
    "DraftRule NewRule NewDest",
    "MissingRoute MissingMenu",
)
for k, t in [
    ("DraftRule", "New route draft"),
    ("NewRule", "Rule from default"),
    ("MissingRoute", "Deleted destination"),
    ("NoRoutes", "No routes"),
    ("Air", "Air Traffic Control"),
    ("Routed", "Grove destination"),
    ("Tested", "Rule matched"),
    ("Fallback", "Default matched"),
    ("DefaultDest", "Default changed"),
    ("Exact", "Exact match"),
    ("AirError", "Invalid rule"),
    ("FromLittle", "Routing from Little Window"),
]:
    initial = k == "Air"
    dest = (
        "Deleted space"
        if k == "MissingRoute"
        else "Little Window"
        if k in ("NewRule", "DraftRule")
        else "Grove"
        if k in ("Routed", "Tested")
        else "Most Recent Space"
    )
    default = "Harbor" if k in ("DefaultDest", "Fallback") else "Little Window"
    body = error("the route's profile has been deleted") if k == "AirError" else ""
    body += row(
        "<b>Routes</b>",
        action("New Route", "DraftRule" if k == "NoRoutes" else "!Additional rules can be reordered by dragging"),
    )
    if k == "NoRoutes":
        body += "No routes yet. Links other apps hand over go to the default destination."
    else:
        body += card(
            row(
                pick("Is equal to" if k == "Exact" else "Contains", "Match" if initial else other)
                + "　"
                + field(
                    "URL" if k == "DraftRule" else "example.com",
                    "NewRule" if k == "DraftRule" else "AirError" if initial else other,
                ),
                action("⊖", "NoRoutes", "danger", "Delete this route"),
            ),
            row(
                "Open in",
                pick(dest, {"Air": "Destination", "NewRule": "NewDest", "MissingRoute": "MissingMenu"}.get(k, other)),
            ),
        )
    body += card(
        row(
            "Default destination",
            pick(default, "DefaultMenu" if initial else other),
            "Where links land when no route takes them.",
            k == "FromLittle",
        )
    )
    value = {"Tested": "https://example.com", "Fallback": "https://lake.test"}.get(k, "https://…")
    body += card(
        row(
            "Test a link",
            field(value, {"Routed": "Tested", "DefaultDest": "Fallback"}.get(k, other)),
            {
                "Tested": "“https://example.com” → route “example.com” opens it in Grove",
                "Fallback": "“https://lake.test” → the default opens it in Harbor",
            }.get(k, "Type a link to see which route (or the default) takes it."),
        )
    )
    screen(k, t, "Air", body, compact=True, back="Little" if k == "FromLittle" else "")
menu(
    "NewDest",
    "Choose a rule destination",
    "NewRule",
    [("Most Recent Space", "Air"), ("Harbor", other), ("Grove", "Routed"), ("✓ Little Window", "~NewRule")],
    225,
)
menu(
    "MissingMenu",
    "Replace deleted destination",
    "MissingRoute",
    [
        ("✓ Deleted space", ""),
        ("Most Recent Space", "Air"),
        ("Harbor", other),
        ("Grove", "Routed"),
        ("Little Window", "NewRule"),
    ],
    225,
)
flow("Configure Little Window", "Little RecordingGlobal GlobalRefused", "SendTo SendGrove", "KeepOpen Remember")
for k, t in [
    ("Little", "Little Window"),
    ("SendGrove", "Open in Grove"),
    ("RecordingGlobal", "Record global shortcut"),
    ("GlobalRefused", "Key already in use"),
    ("KeepOpen", "Keep window open"),
    ("Remember", "Remember frame"),
]:
    body = card(
        row(
            "Which links open in a Little Window",
            action("›", "FromLittle" if k == "Little" else other, "", "Air Traffic Control"),
            "Set in Air Traffic Control: its default destination and routes",
        )
    )
    face = (
        action("Type shortcut", "GlobalRefused", "key record")
        if k == "RecordingGlobal"
        else action("⌥ ⌘ N", "RecordingGlobal", "key")
    )
    body += card(
        row("Open a Little Window from any app", face, "A shortcut that works while Ararat is in the background")
        + (error("Another app is already using this shortcut.") if k == "GlobalRefused" else "")
    )
    body += card(
        row(
            "“Open in” button sends the page to",
            pick("Grove" if k == "SendGrove" else "Most Recent Space", "SendTo" if k == "Little" else other),
            "Most Recent Space, or one space by name",
        ),
        toggle(
            "Close the Little Window after opening in a space",
            k not in ("KeepOpen", "Remember"),
            "KeepOpen" if k == "Little" else other,
        ),
        toggle("Remember its size and place", k == "Remember", "Remember" if k == "KeepOpen" else other),
    )
    screen(k, t, "Little", body)
for k, title, owner, target, top in [
    ("Destination", "Rule destination", "Air", "Routed", 225),
    ("DefaultMenu", "Unmatched links", "Air", "DefaultDest", 312),
    ("SendTo", "Open in destination", "Little", "SendGrove", 290),
]:
    items = ["Most Recent Space", "Harbor", "Grove"] + ([] if owner == "Little" else ["Little Window"])
    selected = "Little Window" if k == "DefaultMenu" else "Most Recent Space"
    menu(
        k,
        title,
        owner,
        [
            (
                ("✓ " if s == selected else "") + s,
                "~" + owner
                if s == selected
                else target
                if s == ("Harbor" if k == "DefaultMenu" else "Grove")
                else other,
            )
            for s in items
        ],
        top,
    )
menu("Match", "Match type", "Air", [("✓ Contains", "~Air"), ("Is equal to", "Exact")], 220)
flow(
    "Assign shortcuts",
    "Shortcuts Recording Held Taken",
    "ShortcutFilter Customized",
    "ShortcutMore NoKeys",
    "Conflict Conflicting",
    "- Refused RetryKey",
    "KeyMenu RemovedKey",
)
for k, t in [
    ("Shortcuts", "Shortcuts"),
    ("Recording", "Recording"),
    ("Held", "Press again to take"),
    ("Taken", "Shortcut reassigned"),
    ("NoKeys", "No matching shortcuts"),
    ("Customized", "Customized shortcuts"),
    ("Conflict", "Duplicate assignments"),
    ("Conflicting", "Conflicting shortcuts"),
    ("Refused", "System refusal"),
    ("RetryKey", "New assignment"),
    ("RemovedKey", "Shortcut removed"),
]:
    body = buttons(
        field("zzz" if k == "NoKeys" else "Search shortcuts", "NoKeys" if k == "Shortcuts" else "~Shortcuts"),
        action("☷", "ShortcutFilter" if k == "Shortcuts" else other, "btn", "Filter shortcuts"),
        action("…", "ShortcutMore" if k == "Shortcuts" else other, "btn", "Shortcut actions"),
    )
    if k == "NoKeys":
        body += heading("No matching shortcuts")
    else:
        active = k in ("Recording", "Held")
        face = {
            "Recording": "Type shortcut",
            "Held": "⌘ T",
            "Taken": "⌘ T",
            "RetryKey": "⇧ ⌘ J",
            "Customized": "⇧ ⌘ J",
            "Conflict": "⌘ T",
            "Conflicting": "⌘ T",
        }.get(k, "None")
        note = {
            "Held": "Held by New Tab — press again to take it",
            "Refused": "This shortcut is reserved by the system.",
            "Conflict": "Conflicting",
            "Conflicting": "Conflicting",
        }.get(k, "")
        dest = {"Recording": "Held", "Held": "Taken", "Refused": "RetryKey"}.get(k, "Recording")
        rows = [
            row(
                "New Space…",
                (action("⌘ Space", "Refused", "key", "Try a reserved key") if k == "Recording" else "")
                + action(face, dest, "key record" if active else "key", "Record New Space"),
                error(note) if note else "",
            )
        ]
        if k != "Customized":
            rows.append(
                row(
                    "New Tab",
                    action(
                        "None" if k in ("Taken", "RemovedKey") else "⌘ T",
                        "KeyMenu" if k == "Shortcuts" else other,
                        "key",
                        "Secondary click New Tab",
                    ),
                    "Conflicting" if k in ("Conflict", "Conflicting") else "",
                )
            )
        if k not in ("Customized", "Conflicting"):
            rows.extend(
                row(name, action(key, other, "key", name))
                for name, key in [
                    ("Rename Space", "None"),
                    ("Next Space", "⌥ ⌘ →"),
                    ("Previous Space", "⌥ ⌘ ←"),
                    ("Focus Next Pane", "None"),
                    ("Focus Previous Pane", "None"),
                ]
            )
        body += '<div class="bindings">' + card(*rows) + "</div>"
    screen(k, t, "Shortcuts", body, compact=True, hero=None)
menu(
    "KeyMenu",
    "New Tab actions",
    "Shortcuts",
    [("Reset to Default", "~Shortcuts"), ("Remove Shortcut", "RemovedKey")],
    263,
)
menu(
    "ShortcutFilter",
    "Filter",
    "Shortcuts",
    [("Customized Shortcuts", "Customized"), ("Conflicting Shortcuts", "Conflicting")],
)
menu("ShortcutMore", "Reset menu", "Shortcuts", [("Reset All Shortcuts", "~Shortcuts")])

flow(
    "Manage site permissions",
    "Websites Sites Site SiteReset",
    "Camera CameraBlocked SiteMenu",
    "- - PipMenu",
    "Defaults TranslationOnly TranslateOff SiteWithRule",
    "EmptySites ConfirmSite SiteCleared",
)
for k, t in [
    ("Websites", "Default permissions"),
    ("CameraBlocked", "Camera blocked"),
    ("Defaults", "More defaults"),
    ("Sites", "Sites with overrides"),
    ("TranslationOnly", "Only translation exclusions"),
    ("EmptySites", "No site settings"),
]:
    if k in ("Websites", "CameraBlocked"):
        body = heading("For every site") + card(
            *(
                row(
                    n,
                    pick(
                        "Block" if n == "Pop-up windows" or k == "CameraBlocked" and n == "Camera" else "Ask",
                        "Camera" if n == "Camera" and k == "Websites" else other,
                    ),
                )
                for n in ("Camera", "Microphone", "Location", "Notifications", "Pop-up windows", "Automatic downloads")
            )
        )
        screen(k, t, "Websites", body, scroll="Defaults", compact=True)
    else:
        body = card(
            row("Sound", pick("Allow", other)),
            row("Automatic picture-in-picture when leaving a video tab", pick("Ask", other)),
        )
        if k in ("TranslationOnly", "Defaults"):
            body += heading("Never offer translation") + card(
                row("elm.test", action("Offer again", "EmptySites" if k == "TranslationOnly" else "Sites"))
            )
        body += heading("Sites with their own settings")
        body += (
            card(
                row(
                    '<span class="tile">B</span>　bay.test',
                    action("›", "Site" if k == "Sites" else "SiteWithRule", "", "bay.test"),
                    "Camera: Allow",
                )
            )
            if k in ("Defaults", "Sites")
            else card(
                row(
                    "No site has custom permissions." if k == "TranslationOnly" else "No site has its own settings yet."
                )
            )
        )
        screen(k, t, "Websites", body, hero="", scroll="~Websites")
menu("Camera", "Camera default", "Websites", [("✓ Ask", "~Websites"), ("Block", "CameraBlocked")], 198)
for k, t in [
    ("Site", "Site exceptions"),
    ("SiteWithRule", "Site beside a translation rule"),
    ("SiteReset", "Permissions removed"),
    ("TranslateOff", "Translation excluded"),
    ("SiteCleared", "Site data cleared"),
]:
    body = (
        ""
        if k == "SiteReset"
        else card(
            row("Camera", pick("Allow", "SiteMenu" if k == "Site" else other)),
            row(
                "Automatic picture-in-picture when leaving a video tab",
                pick("Use default", "PipMenu" if k == "Site" else other),
            ),
        )
    )
    body += (
        card(
            toggle(
                "Never offer translation for this site", k == "TranslateOff", "TranslateOff" if k == "Site" else other
            )
        )
        + card(
            row(
                "Reset permissions",
                action("Reset", "SiteReset" if k == "Site" else "!Reset keeps this page open"),
                "Go back to the settings for every site",
            )
        )
        + card(
            row(
                "Clear cookies and site data",
                action("Clear…", "ConfirmSite" if k == "Site" else "!Confirm before signing out of bay.test", "btn danger"),
                "Signs you out of bay.test",
            )
        )
    )
    screen(
        k,
        t,
        "Websites",
        body,
        hero="bay.test",
        sub="Site settings · Studio",
        back="EmptySites" if k == "SiteReset" else "Defaults" if k == "SiteWithRule" else "Sites",
    )
confirm(
    "ConfirmSite",
    "Confirm site data removal",
    "Site",
    "Clear cookies and site data for bay.test?",
    "This signs you out of bay.test and cannot be undone.",
    "Clear",
    "SiteCleared",
)
menu(
    "PipMenu",
    "Automatic picture-in-picture",
    "Site",
    [("✓ Use default", "~Site"), ("Ask", other), ("Allow", other), ("Block", other)],
    253,
)
menu("SiteMenu", "Camera override", "Site", [("Ask", other), ("✓ Allow", "~Site"), ("Block", other)])
flow(
    "Clear browsing data",
    "Privacy Clear NoCache OnlyHistory NoneChecked",
    "Cookies Allowed",
    "Retention Month",
    "- Range AllTime",
    "- ClearError GpcOff",
)
for k, t in [
    ("Privacy", "Privacy"),
    ("Allowed", "Cookies allowed"),
    ("Month", "One month"),
    ("ClearError", "Clear failed"),
    ("GpcOff", "Global Privacy Control off"),
]:
    body = (
        card(
            row(
                "Clear browsing data", action("Clear…", "Clear" if k == "Privacy" else other), "History, cookies, cache"
            )
        )
        + card(
            row(
                "Third-party cookies",
                pick("Allow" if k == "Allowed" else "Block", "Cookies" if k == "Privacy" else other),
            ),
            toggle(
                "Ask sites not to sell or share my data",
                k != "GpcOff",
                "GpcOff" if k == "Privacy" else other,
                "Sends Global Privacy Control",
            ),
        )
        + heading("History")
        + card(
            row(
                "Keep history for",
                pick("One month" if k == "Month" else "One year", "Retention" if k == "Privacy" else other),
            )
        )
    )
    screen(k, t, "Privacy", body + (error("Some data could not be cleared.") if k == "ClearError" else ""))
menu("Cookies", "Third-party cookies", "Privacy", [("✓ Block", "~Privacy"), ("Allow", "Allowed")], 245)
menu(
    "Retention",
    "History retention",
    "Privacy",
    [
        (s, "Month" if s == "One month" else "~Privacy" if s == "✓ One year" else other)
        for s in ("One week", "One month", "Three months", "✓ One year", "Forever")
    ],
    300,
)
for i, k in enumerate(("Clear", "NoCache", "OnlyHistory", "NoneChecked", "AllTime")):
    count = 3 if i == 4 else 3 - i
    body = (
        "<strong>Clear browsing data</strong>"
        + row("From", pick("All time" if i == 4 else "Last hour", "Range" if i == 0 else other))
        + row("Profile", "Studio")
    )
    for n, name in enumerate(("History", "Cookies and other site data", "Cached images and files")):
        dest = (
            ["OnlyHistory", "NoCache", "Clear"][n]
            if i == 3 and n == 0
            else ["NoneChecked", "OnlyHistory", "NoCache"][n]
            if count == n + 1 and i != 4
            else other
        )
        body += action(("☑　" if n < count else "☐　") + name, dest, "choice")
    body += '<div class="sub">The Archive and your tabs stay.</div>' + buttons(
        action("Cancel", "~Privacy", "btn primary"),
        action("Clear", "Privacy" if count else "", "btn clear" if count else "btn disabled"),
    )
    overlay(k, ["Clear browsing data", "Keep cache", "History only", "Clear disabled", "All time"][i], "Privacy", body)
menu(
    "Range",
    "Time range",
    "Clear",
    [
        (s, "AllTime" if s == "All time" else "~Clear" if s == "✓ Last hour" else other)
        for s in ("✓ Last hour", "Last 24 hours", "Last 7 days", "Last 4 weeks", "All time")
    ],
)

flow(
    "Manage extensions",
    "Extensions ProfileMenu LoadingExtensions EmptyExtensions Installing Installed",
    "Actions RemoveExtension Removed",
    "Review Reviewed Disabled",
    "ExtensionCheck InstallFailed",
)
for k, t in [
    ("Extensions", "Installed extensions"),
    ("LoadingExtensions", "Loading extensions"),
    ("EmptyExtensions", "No extensions"),
    ("Installing", "Installing"),
    ("Installed", "Installed in Alpine"),
    ("Removed", "Extension removed"),
    ("Reviewed", "Permissions accepted"),
    ("Disabled", "Extension off"),
    ("ExtensionCheck", "Checking for updates"),
    ("InstallFailed", "Installation failed"),
]:
    alpine = k in ("LoadingExtensions", "EmptyExtensions", "Installing", "Installed", "InstallFailed")
    body = (
        card(
            row(
                "Profile",
                pick("Alpine" if alpine else "Studio", "ProfileMenu" if k == "Extensions" else other),
                "Extensions are installed per profile",
            )
        )
        + card(
            row(
                "Extension Updates",
                action(
                    "Check for Updates",
                    "ExtensionCheck" if k == "Extensions" else other,
                    "btn disabled" if k == "ExtensionCheck" else "btn",
                ),
                "Checking…" if k == "ExtensionCheck" else "",
            )
        )
        + heading("Installed")
    )
    if k == "LoadingExtensions":
        body += card(row("Loading extensions…"))
    elif alpine and k != "Installed":
        body += (
            card(row("No extensions in this profile yet."))
            + heading("Installed in Other Profiles")
            + card(
                row(
                    '<span class="tile">L</span>　Leaf notes',
                    action("Installing…", "", "btn disabled") if k == "Installing" else action("Install", "Installing"),
                    "Studio" + (error("Web Store installation is unavailable.") if k == "InstallFailed" else ""),
                )
            )
        )
    else:
        rows = []
        if k != "Removed":
            rows.append(
                row(
                    '<span class="tile">L</span>　Leaf notes',
                    action('<span data-name="Switch" class="track on"><i></i></span>', other, "", "Enable Leaf notes")
                    + action("…", "Actions" if k == "Extensions" else other, "", "Leaf notes actions"),
                    "Collect notes while reading",
                )
            )
        if not alpine:
            control = (
                action(
                    '<span data-name="Switch" class="track' + (" on" if k == "Reviewed" else "") + '"><i></i></span>',
                    "Disabled" if k == "Reviewed" else "Reviewed",
                    "",
                    "Enable Tides",
                )
                if k in ("Reviewed", "Disabled")
                else action("Review…", "Review" if k == "Extensions" else other)
            )
            rows.append(
                row(
                    '<span class="tile">T</span>　Tides',
                    control + action("…", other, "", "Tides actions"),
                    "Local tide chart",
                )
            )
        body += card(*rows)
    screen(k, t, "Extensions", body, compact=True)
advance("LoadingExtensions", "EmptyExtensions")
advance("Installing", "Installed")
menu("ProfileMenu", "Choose profile", "Extensions", [("✓ Studio", "~Extensions"), ("Alpine", "LoadingExtensions")])
menu(
    "Actions",
    "Extension menu",
    "Extensions",
    [
        ("On all sites", other),
        ("✓ On click", "~Extensions"),
        ("Pin to Sidebar", other),
        ("Manage Extension", system),
        ("Remove…", "RemoveExtension"),
    ],
    294,
)
confirm(
    "RemoveExtension",
    "Remove Leaf notes",
    "Extensions",
    "Remove “Leaf notes”?",
    "This removes the extension and its data from this profile.",
    "Remove",
    "Removed",
)
overlay(
    "Review",
    "Review permissions",
    "Extensions",
    "<strong>Tides · permission review</strong>Browser dialog · example<br><br>Read and change data on bay.test"
    + buttons(action("Cancel", "~Extensions"), action("Enable", "Reviewed", "btn primary")),
)

flow(
    "Unlock saved sign-ins",
    "Passwords Loading Saved Filtered NoMatches",
    "- - SavedScrolled",
    "Denied LoadFailed Empty",
    "NoBio FillAuth FillChanged ManagerOff OfferOff",
    "- FillDenied",
    "PasswordBack",
)
for k, t in [
    ("Passwords", "Locked passwords"),
    ("Denied", "Authentication failed"),
    ("Loading", "Loading saved passwords"),
    ("NoBio", "No biometric signal"),
    ("LoadFailed", "Read failed"),
    ("Saved", "Saved passwords"),
    ("Empty", "No saved passwords"),
    ("Filtered", "One match"),
    ("NoMatches", "No matches"),
    ("FillAuth", "Waiting for fresh device authentication"),
    ("FillDenied", "Fill authentication refused"),
    ("FillChanged", "Fill authentication changed"),
    ("ManagerOff", "Manager off"),
    ("OfferOff", "Save offers disabled"),
]:
    body = card(
        toggle(
            "Use Ararat’s password manager",
            k != "ManagerOff",
            "ManagerOff" if k == "Passwords" else other,
            "Profile: Studio",
        ),
        toggle("Offer to save passwords", k != "OfferOff", "OfferOff" if k == "Passwords" else other),
        ""
        if k == "NoBio"
        else toggle(
            "Fill passwords",
            k != "FillChanged",
            "FillAuth"
            if k in ("Passwords", "FillDenied")
            else ""
            if k == "FillAuth"
            else "!Requires fresh device authentication",
            "Touch ID is asked before filling",
        ),
    )
    body += heading("Saved passwords")
    if k in ("Saved", "Filtered", "NoMatches", "Empty"):
        query = {"Filtered": "bay", "NoMatches": "bayz"}.get(k, "Search passwords")
        body += buttons(
            field(query, {"Saved": "Filtered", "Filtered": "NoMatches", "NoMatches": "~Saved"}.get(k, other)),
            action("Add…", "AddEmpty" if k == "Empty" else "Add" if k == "Saved" else other),
        )
        if k in ("Empty", "NoMatches"):
            body += card(row("No saved passwords." if k == "Empty" else "No matching passwords."))
        else:
            body += card(
                row(
                    '<span class="tile">B</span>　bay.test',
                    "••••••••　" + action("›", "Detail" if k == "Saved" else "FilteredDetail", "", "Open bay.test"),
                    "lark",
                )
            )
    elif k in ("LoadFailed", "Loading"):
        body += card(row("Loading saved passwords…" if k == "Loading" else "Saved passwords could not be loaded."))
    else:
        body += card(
            row(
                "Passwords are locked",
                action(
                    "Unlock with Touch ID…",
                    "" if k == "FillAuth" else "Loading",
                    "btn disabled" if k == "FillAuth" else "btn",
                ),
            )
        )
        if k == "Denied":
            body += error("Could not unlock saved passwords.")
    if k == "FillDenied":
        body += error("Could not change authentication before filling.")

    screen(k, t, "Passwords", body, back="PasswordBack", compact=True, scroll="SavedScrolled" if k == "Saved" else "")
    if k == "Saved":
        screen("SavedScrolled", "Scrolled passwords", "Passwords", body, hero="", back="PasswordBack", compact=True, scroll="~Saved")
advance("Loading", "Saved")
advance("FillAuth", "FillChanged")
screen("PasswordBack", "Left passwords and locked", "General", general("PasswordBack"), forward="Passwords")

flow(
    "Edit a sign-in",
    "Detail Shown UserDraft Edited Discard NameOnly Updated",
    "FilteredDetail - - DeleteSign",
    "Add AddFilled Added",
    "AddEmpty EmptyFilled",
    "AddError",
)
discard_returns = {}
for k, t in [
    ("Detail", "Masked sign-in"),
    ("FilteredDetail", "Filtered sign-in"),
    ("Shown", "Password shown"),
    ("UserDraft", "User name edited"),
    ("Edited", "Both fields edited"),
    ("NameOnly", "User name draft retained"),
    ("Updated", "Changes saved"),
]:
    shown = k in ("Shown", "UserDraft", "Edited")
    dirty = k in ("UserDraft", "Edited", "NameOnly")
    name = "robin" if dirty or k == "Updated" else "lark"
    fieldValue = ("sample-edit" if k == "Edited" else "sample-only") if shown else "••••••••"
    body = '<div data-name="Page heading" class="hero"><div class="tile">B</div><div class="title">bay.test</div><div class="sub">Saved password</div></div>'
    body += card(
        row(
            "User name",
            field(name, "UserDraft" if k == "Shown" else "NameOnly" if k == "Detail" else other)
            + action("Copy", "!Copies the saved user name"),
        ),
        row(
            "Password",
            field(fieldValue, "Edited" if k == "UserDraft" else other if shown else "")
            + action(
                "Hide" if shown else "Show",
                {"Edited": "Discard", "Shown": "~Detail", "UserDraft": "NameOnly", "Detail": "Shown"}.get(k, other),
            ),
        ),
        row("Website", action("Open", "!Opens bay.test in Studio"), "https://bay.test"),
    )
    body += (buttons(action("Save Changes", "Updated", "btn primary")) if dirty else "") + card(
        row(
            "Delete password",
            action("Delete…", "DeleteSign" if k == "NameOnly" else "Delete" + k, "btn danger"),
            "Ararat stops filling it on bay.test",
        )
    )
    if k == "Updated":
        body = (
            heading("Saved passwords")
            + buttons(field("Search passwords", other), action("Add…", other))
            + card(row("bay.test", "••••••••", "robin"))
        )
    back = "PasswordBack" if k == "Updated" else "Filtered" if k == "FilteredDetail" else "Saved"
    if dirty:
        discard_returns[k] = back
        back = "Discard" + k
    screen(k, t, "Passwords", body, hero=None if k == "Updated" else False, back=back, compact=k == "Updated")
deletions = ["Detail", "FilteredDetail", "Shown", "UserDraft", "Edited"]
for owner in deletions:
    confirm("Delete" + owner, "Delete from " + m.screens[owner][0], owner, "Delete password?", "", "Delete", "Empty")
flow("Confirm sign-in deletion", *("Delete" + owner for owner in deletions))
overlay(
    "Discard",
    "Discard password edit",
    "Edited",
    "<strong>Discard the password edit?</strong>"
    + buttons(
        action("Keep Editing", "~Edited", "btn primary"), action("Discard Password Edit", "NameOnly", "btn danger")
    ),
)
confirm(
    "DeleteSign",
    "Confirm password deletion",
    "NameOnly",
    "Delete password?",
    "Ararat stops filling it on bay.test.",
    "Delete",
    "Empty",
)
for k, t in [
    ("Add", "Add password"),
    ("AddFilled", "Filled sign-in"),
    ("AddEmpty", "Add first password"),
    ("EmptyFilled", "First sign-in filled"),
    ("AddError", "Could not add"),
]:
    filled = k in ("AddFilled", "EmptyFilled", "AddError")
    first = k in ("AddEmpty", "EmptyFilled")
    target = "EmptyFilled" if first else "AddFilled"
    body = '<div data-name="Page heading" class="hero"><div class="title">Add password</div></div>' + card(
        *(
            row(label, field(value if filled else label, target if not filled or k == "AddError" else other))
            for label, value in [
                ("Website", "https://bay.test" if first else "https://elm.test"),
                ("User name", "lark"),
                ("Password", "••••••••"),
            ]
        )
    )
    if k == "AddError":
        body = body.replace("••••••••", "Password") + error(
            "Could not add this password. Check the website and password, or look for an existing sign-in."
        )
    back = "Empty" if first else "Saved"
    if filled:
        discard_returns[k] = back
        back = "Discard" + k
    body += buttons(
        action("Cancel", "~" + back),
        action(
            "Save",
            ("Saved" if first else "Added") if filled and k != "AddError" else "AddError" if k == "Add" else other,
            "btn primary",
        ),
    )
    screen(k, t, "Passwords", body, hero=False, back=back)
screen(
    "Added",
    "Two saved passwords",
    "Passwords",
    heading("Saved passwords")
    + buttons(field("Search passwords", other), action("Add…", other))
    + card(row("bay.test", "••••••••", "lark"), row("elm.test", "••••••••", "lark")),
    back="PasswordBack",
    compact=True,
)

flow("Discard unsaved sign-in changes", "DiscardUserDraft DiscardEdited DiscardNameOnly", "DiscardAddFilled DiscardEmptyFilled DiscardAddError")
for owner, target in discard_returns.items():
    overlay(
        "Discard" + owner,
        "Discard changes from " + m.screens[owner][0],
        owner,
        "<strong>Discard changes?</strong>"
        + buttons(action("Keep Editing", "~" + owner, "btn primary"), action("Discard", "~" + target, "btn danger")),
    )

flow("Respond on a page", "SavePrompt PromptShown Page", "UpdatePrompt UpdatedPage", "AutoSaved", "AutoUpdated")
for k, t in [("Page", "Return to page"), ("UpdatedPage", "Return to Little Window")]:
    window = "Little Window" if k == "UpdatedPage" else "Page"
    drawings[k] = (
        f'<div class="e"><div class="page">{window} · example　　　bay.test<div class="paper"><div class="title">Bay journal</div><br>Field notes　 /　 Spring</div></div></div>'
    )
    register(k, t, drawings[k])
for k, t in [
    ("SavePrompt", "Save password"),
    ("PromptShown", "Visible password"),
    ("UpdatePrompt", "Update password"),
    ("AutoSaved", "Automatic save"),
    ("AutoUpdated", "Automatic update"),
]:
    update = k in ("UpdatePrompt", "AutoUpdated")
    owner = "UpdatedPage" if update else "Page"
    body = (
        "<strong>"
        + ("Password updated" if update else "Password saved" if k == "AutoSaved" else "Save password?")
        + "</strong>bay.test"
    )
    if k.startswith("Auto"):
        body += buttons(action("Done", "~" + owner, "btn primary"))
    else:
        verb = "Update" if update else "Save"
        body = (
            f"<strong>{verb} password?</strong>bay.test"
            + row("User name", field("lark", other))
            + row(
                "Password",
                field("sample-only" if k == "PromptShown" else "••••••••", other)
                + action(
                    "◉",
                    "~SavePrompt" if k == "PromptShown" else "PromptShown" if not update else other,
                    "",
                    "Hide password" if k == "PromptShown" else "Show password",
                ),
            )
        )
        body += buttons(
            "" if update else action("Never for This Site", owner),
            action("Not Now", "~" + owner),
            action(verb, owner, "btn primary"),
        )
    parts[k] = f'<div class="modal" style="left:380px">{body}</div>'
    register(k, t, inert(drawings[owner])[:-6] + parts[k] + "</div>")

flow(
    "Set up sync",
    "Sync Create Provision Proof Merge",
    "Unavailable InvalidSetup - - Later",
    "- PairJoin PairFilled PairWait PairCancelled",
    "- Recover RecoveryFilled ReviewDevices Recovery",
    "- - - - ConflictMerge Choice",
)


def sync(k, t, group, body, status="Sync is off", **kwargs):
    connection = heading("Connection") + card(row("↻　" + status))
    screen(k, t, "Sync", connection + heading(group) + card(body), compact=True, **kwargs)


screen("Unavailable", "Workspace unavailable", "Sync", row("Sync is unavailable for this workspace."))
sync(
    "Sync",
    "Set up sync",
    "Set up sync",
    row(action("Create a sync group", "Create"))
    + row(action("Join with a recovery phrase", "Recover"))
    + row(action("Pair with another Mac", "PairJoin")),
)


def deployment(dest):
    filled = dest == other
    return (
        row("Relay origin", field("https://sync.example.net", dest))
        + row("Deployment generation", field("3" if filled else "Generation", dest))
        + row("Operator public key", field("sample · 83…ab" if filled else "Public key", dest))
    )


for k, t in [
    ("Create", "Deployment details"),
    ("Provision", "Request prepared"),
    ("Proof", "Signed proof required"),
    ("InvalidSetup", "Invalid deployment"),
    ("PairJoin", "Join by code"),
    ("PairFilled", "Pairing details"),
    ("PairCancelled", "Code cleared after cancellation"),
    ("Recover", "Join with recovery phrase"),
    ("RecoveryFilled", "Phrase entered"),
]:
    target = {
        "Create": "Provision",
        "InvalidSetup": "Provision",
        "PairJoin": "PairFilled",
        "Recover": "RecoveryFilled",
    }.get(k, other)
    body = deployment(target)
    if k.startswith("Pair"):
        filled = k == "PairFilled"
        body += row(
            "Pairing link or rendezvous ID", field("sample-id" if filled or k == "PairCancelled" else "Link", target)
        ) + row("Pairing code", field("••••••" if filled else "Code", "PairFilled" if k == "PairCancelled" else target))
        cta = action("Start pairing", "PairWait" if filled else "", "btn" if filled else "btn disabled")
    elif k.startswith("Recover"):
        filled = k == "RecoveryFilled"
        body += row("24-word recovery phrase", field("••••••••••" if filled else "Phrase", target))
        cta = action("Review Recovery", "ReviewDevices" if filled else "", "btn" if filled else "btn disabled")
    else:
        cta = action(
            "Export public provisioning request…",
            "Proof" if k == "Provision" else "InvalidSetup" if k == "Create" else other,
        )
        if k == "Proof":
            body += row(action("Import signed operator proof…", "Merge"))
        if k == "InvalidSetup":
            body += error("Enter the deployment generation and operator public key in hexadecimal.")
    sync(k, t, "Set up sync", body + buttons(action("Back", "~Sync"), cta), hero="")
sync(
    "PairWait",
    "Waiting for approval",
    "Pair a Mac",
    row("Waiting for the other Mac.", action("Cancel Pairing", "~PairCancelled")),
)
sync(
    "ReviewDevices",
    "Identify lost Macs",
    "Recover workspace",
    row("Name any lost Macs. Confirm the devices that will retain access before continuing.")
    + toggle("Mac 72B4", False, other)
    + buttons(action("Review Devices", "Recovery")),
)
sync(
    "Recovery",
    "Confirm recovery",
    "Recover workspace",
    toggle("Mac 72B4", False, other) + buttons(action("Confirm Recovery", "ConflictMerge")),
)

sync("Later", "Merge deferred", "First sync", row(action("Review Workspace Merge", "Merge")))
for k, t in [("Merge", "Review first sync"), ("ConflictMerge", "Resolve a conflict"), ("Choice", "Keep both selected")]:
    blocked = k != "Merge"
    body = row("3 additions · 2 matched spaces · 0 reassigned · 0 deletion markers · 0 local only")
    if blocked:
        body += row(
            "Resolve each conflict, then update the preview.", "", "Harbor · name　　 This Mac: Harbor　　 Shared: Cove"
        )
        body += buttons(
            action("This Mac", other),
            action("Shared", other),
            action("Keep Both", "Choice" if k == "ConflictMerge" else "", "btn primary" if k == "Choice" else "btn"),
            action("Exclude", other),
        )
    body += row("Profile and space mapping", pick("Profiles", other)) + row(
        "On this Mac　Studio", pick("Shared　Studio", other) + action("Update Mapping", other)
    )
    body += buttons(
        action("Update Preview", "Merge" if k == "Choice" else other),
        action("Review Later", "Later" if not blocked else other),
        action("Enable Sync", "" if blocked else "Devices", "btn disabled" if blocked else "btn primary"),
    )
    sync(k, t, "Review first sync", body, "Sync is off", hero="")
flow(
    "Manage synced Macs",
    "Devices Invite Approval Paired",
    "Phrase PhraseSaved",
    "Rotation Rotating RemoveMac",
    "Fence Restored Replacement",
    "Paused AuthError",
)
for k, t in [
    ("Devices", "Devices"),
    ("Paired", "New Mac approved"),
    ("Paused", "Relay refused"),
    ("AuthError", "Device verification failed"),
]:
    body = row("Mac 72B4", "This Mac", "Revision 4 · First verified today")
    if k == "Paired":
        body += row("Mac 93C2", action("Remove…", "RemoveMac"), "Revision 1")
    body += buttons(
        action("Pair a Mac", "Invite" if k == "Devices" else other),
        action("Show Recovery Phrase", "Phrase" if k == "Devices" else other),
        action("Change Recovery Phrase…", "Rotation" if k == "Devices" else other),
    )
    body += buttons(action("Re-enroll Restored Copy…", "Fence" if k == "Devices" else other))
    if k == "AuthError":
        body += error("Device authentication failed.")
    sync(
        k,
        t,
        "Devices",
        body,
        "Sync is paused. Local edits are retained." + error("The relay denied authorization. Edits remain on this Mac.")
        if k == "Paused"
        else "Independently verified · Last verified today",
    )
for k, t in [("Phrase", "Record recovery phrase"), ("PhraseSaved", "Phrase recorded")]:
    body = (
        "<strong>Recovery phrase</strong>Store these 24 words somewhere you can access if you lose every synced Mac.<br><br><code>"
        + " ".join(f"demo{i:02}" for i in range(1, 25))
        + "</code>"
    )
    body += row(
        action(
            ("☑" if k == "PhraseSaved" else "☐") + " I saved all 24 words in order",
            "Phrase" if k == "PhraseSaved" else "PhraseSaved",
            "",
        ),
        action(
            "Done", "~Devices" if k == "PhraseSaved" else "", "btn primary" if k == "PhraseSaved" else "btn disabled"
        ),
    )
    overlay(k, t, "Devices", body)
for k, title in [("Invite", "Pair a Mac"), ("Approval", "Verify device ID")]:
    invite = row("▦　Pairing link QR code · example", "", "sync.example.net/demo · SAMPLE · Expires at 15:30")
    if k == "Invite":
        invite += row(
            action("Waiting for the other Mac.", "Approval", "", "(by itself)"), action("Cancel Pairing", "~Devices")
        )
    else:
        invite += row("Verify that both Macs show this device ID before approving.", "", "Mac 93C2") + buttons(
            action("Cancel Pairing", "~Devices"), action("Approve Pairing", "Paired")
        )
    body = (
        heading("Connection")
        + card(row("↻　Independently verified"))
        + heading("Devices")
        + card(
            row("Mac 72B4", "This Mac", "Revision 4 · First verified today")
            + buttons(
                action("Pair a Mac", other),
                action("Show Recovery Phrase", system),
                action("Change Recovery Phrase…", other),
            )
            + buttons(action("Re-enroll Restored Copy…", other))
        )
        + heading("Pair a Mac")
        + card(invite)
    )
    screen(k, title, "Sync", body, hero="", compact=True)
sync(
    "RemoveMac",
    "Review device removal",
    "Devices",
    row("Mac 72B4", "This Mac")
    + row("Mac 93C2", "Remove…")
    + row("These devices lose access unless you choose to keep them. A listed device may be one of your Macs.")
    + buttons(action("Confirm Rotation", "Rotating")),
    "Independently verified · Last verified today",
)
sync(
    "Rotation",
    "Review device access",
    "Devices",
    row("Mac 72B4", "This Mac")
    + row("These devices lose access unless you choose to keep them. A listed device may be one of your Macs.")
    + buttons(action("Confirm Rotation", "Rotating")),
    "Independently verified · Last verified today",
)
screen("Rotating", "Rotation in progress", "Sync", heading("Connection") + card(row("↻　Rotation snapshot queued")))
advance("Rotating", "Devices")
confirm(
    "Fence",
    "Confirm restored copy",
    "Devices",
    "Treat this workspace as a restored copy?",
    "The current writer will stop uploading. Review and approve a replacement before it can sync again.",
    "Fence Restored Writer",
    "Restored",
)
for k, t in [("Restored", "Restored writer"), ("Replacement", "Review replacement")]:
    body = row(
        "Stored writer 72B4",
        "",
        "The independent pins survived. The replacement must verify a history that reaches them.",
    )
    body += (
        row("Replace 72B4 with 64E2", action("Confirm Writer Replacement", "Devices"))
        if k == "Replacement"
        else row(action("Review Replacement With This Mac’s Key", "Replacement"))
        + row(action("› Use the recovery phrase instead", "Recover", ""))
    )
    sync(k, t, "Restore sync", body, "Restored writer fenced")

flow(
    "Check for updates",
    "About Checking Available Download Ready",
    "Dev Current Incompatible Unknown",
    "Credits Failed Automatic",
)
updates = {
    "About": ("No recent update check", "", "Check for Updates"),
    "Automatic": ("No recent update check", "", "Check for Updates"),
    "Dev": ("Updates are unavailable", "", ""),
    "Checking": ("Checking for updates…", "", ""),
    "Current": ("Ararat is up to date", "Checked today", "Check for Updates"),
    "Incompatible": ("No compatible update", "A newer macOS version is required.", "Check for Updates"),
    "Available": ("Ararat 1.4 is available", "", "Check for Updates"),
    "Download": ("Downloading Ararat 1.4…", "", ""),
    "Unknown": ("Downloading Ararat 1.4…", "", ""),
    "Ready": UPDATE_READY,
    "Failed": ("Couldn’t check for updates", "Connection lost.", "Try Again"),
}
for k, (title, detail, button) in updates.items():
    control = (
        action(button, {"Ready": "!Restart is outside Play", "Available": "Checking"}.get(k, "Checking"))
        if button
        else ""
    )
    if k == "Checking":
        control = "◌"
    if k in ("Download", "Unknown"):
        control = (
            '<div class="meter" style="width:160px"><i style="width:'
            + ("60%" if k == "Download" else "24%;margin-left:38%")
            + '"></i></div>'
        )
    if k == "Available":
        titleFace = action(title, "Download", "", "(by itself)")
    else:
        titleFace = title
    body = settings_about(
        titleFace, control, detail, "Automatic" if k == "About" else other,
        "Credits" if k == "About" else other, enabled=k != "Automatic", dev=k == "Dev", system=system,
    )
    screen(
        k,
        {"About": "About Ararat", "Automatic": "Automatic checks off", "Unknown": "Unknown total"}.get(k, title),
        "About",
        body,
        sub="Development build · built on Chromium" if k == "Dev" else ABOUT_VERSION,
        compact=True,
    )
for k, d in [("Checking", "Available"), ("Download", "Ready"), ("Unknown", "Ready")]:
    advance(k, d)
overlay(
    "Credits",
    "Acknowledgements",
    "About",
    "<strong>Acknowledgements</strong>"
    + "".join(row(action(n, system)) for n in ("Chromium Credits", "Ardia", "Cra"))
    + buttons(action("Done", "~About", "btn primary")),
)

captions = {k: group + " › " + m.screens[k][0] for group, grid in flows for line in grid for k in line if k}

for owner_key, owner in owners.items():
    assert ("Dismiss", "#" + owner, "back") in m.screens[owner_key][2]
for key, destination in {
    "Managed": "Profiles",
    "ManagedHarbor": "Managed",
    "ManagedGrove": "Managed",
    "FromLittle": "Little",
    "Look": "Appearance",
    "Work": "Space",
    "SiteReset": "EmptySites",
    "Detail": "Saved",
    "FilteredDetail": "Filtered",
    "Add": "Saved",
    "AddEmpty": "Empty",
    "Filtered": "PasswordBack",
    "Empty": "PasswordBack",
    "Saved": "PasswordBack",
    "Updated": "PasswordBack",
    "Added": "PasswordBack",
    "Space": "FirstSpaces",
}.items():
    assert ("Back", "#" + destination, "back") in m.screens[key][2]
for owner, target in discard_returns.items():
    dialog = "Discard" + owner
    assert ("Back", "#" + dialog, "back") in m.screens[owner][2]
    assert ("Keep Editing", "#" + owner, "back") in m.screens[dialog][2]
    assert ("Discard", "#" + target, "back") in m.screens[dialog][2]
for key in ("Saved", "Updated", "Added"):
    assert not any(label == "Forward" and target for label, target, *_ in m.screens[key][2])
for name in ("Harbor", "Grove"):
    assert (name, "#Managed" + name) in m.screens["Managed"][2]
for key, direction in [("Space", "Previous"), ("Work", "Next"), ("Last", "Previous"), ("Last", "Next")]:
    assert not any(label == direction + " space" and target for label, target, *_ in m.screens[key][2])
assert ("Clear…", "#ConfirmSite") in m.screens["Site"][2]
assert ("Cancel", "#Site", "back") in m.screens["ConfirmSite"][2]
assert ("Clear", "#SiteCleared") in m.screens["ConfirmSite"][2]
assert ("Install", "#Installing") in m.screens["EmptyExtensions"][2]
assert "Devices" in drawings["Invite"] and "Devices" in drawings["Approval"]
assert "••••••" not in drawings["PairCancelled"]
assert ("(by itself)", "#FillChanged") in m.screens["FillAuth"][2]
for file in ("spec.md", "spec.ja.md"):
    spec = (feature / file).read_text()
    seen = set(re.findall(r"\[mock\]\(mock/index.html#(\w+)\)", spec))
    for caption, key in re.findall(r"\[([^\]]+ › [^\]]+)\]\(mock/index.html#(\w+)\)", spec):
        assert captions[key] == caption, (caption, key)
    pending = list(seen)
    while pending:
        for label, target, *_ in m.screens[pending.pop()][2]:
            if target and target[1:] not in seen and "Preview" not in label:
                seen.add(target[1:])
                pending.append(target[1:])
    assert seen == set(m.screens), set(m.screens) - seen
m.set_tokens(intro="Ararat settings and shared tokens from Swift and mock-values.json. Secondary text, button ink and native controls are offline samples.", **tokens)

def sheet(title, intro, samples, keys, size=542):
    cells = ""
    for key in keys:
        caption = m.screens[key][0]
        mode = " night" if 'class="e night"' in drawings.get(key, "") else ""
        part = box(inert(samples[key]), f"width:{size}px", "e sample" + mode, title + " · " + caption)
        cells += box(box(escape(caption), "font-size:13px;font-weight:600") + part, f"flex-direction:column;gap:8px;width:{size}px")
    head = box(title, "font-size:24px;font-weight:650") + box(intro, "max-width:76ch;font-size:15px;line-height:1.45")
    root = box(head + box(cells, "flex-wrap:wrap;align-items:start;gap:24px"), f"flex-direction:column;gap:16px;padding:16px;width:{m.pw}px;box-sizing:border-box;font-family:{FONT};color:#182a2e")
    columns = (m.pw - 8) // (size + 24)
    m.sheet("Parts-" + title.replace(" ", "-"), title, root, 180 + 600 * ((len(keys) + columns - 1) // columns))

sheet("Pane list", "Search replaces the fourteen panes. The detail stays open when no row matches.", rails, ["General", "Dark", "Search", "Hit", "NoMatch"], 180)
sheet("History and heading", "The capsule keeps its width as the page heading gives way to the toolbar title.", headers, ["FirstSpaces", "Previous", "Passwords", "SavedScrolled", "Space", "Site", "Dark", "About"])
notes = [
    "The value follows the label. Make Default disappears when the Mac reports success.",
    "Reset uses the shared sidebar width. The interval belongs to the displayed profile.",
    "The app theme changes the card colours. Look applies only to the sidebar.",
    "The name fills the space before two fixed columns. The pager stops at either end.",
    "Deletion waits for downloads and can stop before the profile is removed.",
    "The first match takes the link. The default receives unmatched addresses.",
    "A refused global shortcut leaves the previous binding in place.",
    "The recorder captures one chord. A conflict names the command that holds it.",
    "Defaults limit the menu choices. Reset leaves the separate site data action available.",
    "The sheet keeps the profile and time range visible. Clear needs at least one category.",
    "Install runs once. Pending work disables installation across the list.",
    "Unlock precedes the list. Filtering narrows it without changing the saved entries.",
    "Hide can discard the password alone. Saving ends the temporary Back step.",
    "Cancel returns to the same editor with its draft.",
    "Keep Editing preserves both fields. Discard restores the list.",
    "Prompts stay over their page. Automatic changes need only acknowledgement.",
    "The first merge waits for review of the deployment and profile mappings.",
    "The devices remain visible during pairing. Compare identities before approval.",
    "A known length fills the bar proportionally. Restart appears only when ready.",
]
for (title, grid), note in zip(flows, notes, strict=True):
    sheet(title, note, parts, [key for line in grid for key in line if key and key not in ("Page", "UpdatedPage")])
m.build(flows, __file__)
