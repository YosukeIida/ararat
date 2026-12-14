---
name: speckit-screen-flow-mock
description: Draw this feature's screens in the app's look and how they connect, as a mock you can tap through in one HTML file; on request, add the parts, their layers and the tokens a developer builds from
compatibility: Requires spec-kit project structure with .specify/ directory
metadata:
  author: YosukeIida
  source: screen-flow:commands/speckit.screen-flow.mock.md
  version: 0.4.0
user-invocable: true
disable-model-invocation: false
---

# Screen flow mock

## User Input

```text
$ARGUMENTS
```

Consider the user input before proceeding (if not empty). It may narrow the screens to draw, point at an implementation to read, ask for stage 2, or ask for a Design artifact.

## Goal

spec.md says what must work. This command draws the screens a user sees and the states they can be in, in two stages, so that each review costs only what it needs.

**Stage 1, the screens and how they connect** (always). A reviewer can answer without running the app:

- what each screen looks like in each state (loading, failed, empty, a menu open, ...), drawn in the app's colours, type and layout
- which screen opens when each control is tapped, including failures and what the app does on its own, drawn as a flow map: an arrow from each control to the screen it opens, as Figma draws prototype connections, with a control that repeats across a flow's screens drawn once

**Stage 2, the parts a developer builds from** (only when asked; see step 4). It adds:

- every state of each part, side by side
- each part's layers with their auto layout, padding, gaps, sizes, radii and colours, which the page reads from the drawing itself, as Figma's Dev Mode does
- the tokens: colours, type, spacing and radius

Stage 1 decides which screens, states and transitions there are, which is what is settled before a PoC. It runs before the technical plan, from spec.md, because drawing every state finds the decisions the spec has not made while they are still cheap to change: a missing pathway is easier to add to a drawing than to a built system (Karl Wiegers, "In Search of Excellent Requirements"; SWEBOK v3, section 3.2), and BMAD runs UX design before architecture for the same reason. The decisions it finds go back to spec.md as screen questions. It runs again after the plan to draw what the plan decided. Stage 2 fixes the exact values, which matter once someone builds the parts. Low-fidelity work comes first because it is quicker to make and to change (Nielsen Norman Group, "UX Prototypes: Low Fidelity vs. High Fidelity", 2016); here stage 1 keeps the app's look and drops only the part catalogue, the layer names and the tokens.

The page that shows them is the generator's, and it behaves like Figma: the flow map opens fitted to the window and pans and zooms like Figma's canvas, clicking a screen keeps its arrows highlighted, and Play opens one screen to tap through. gen.py supplies the screens, their links, where each screen sits on the map, and in stage 2 the part sheets and tokens.

Draw only the screens this feature adds or changes. Existing screens that the flow passes through are drawn from the code, or drawn as stand-ins that say so on the screen.

## Outline

1. **Setup.** From the repository root run `.specify/scripts/bash/check-prerequisites.sh --json --paths-only` (PowerShell: `.specify/scripts/powershell/check-prerequisites.ps1 -Json -PathsOnly`) and parse `FEATURE_DIR`, `FEATURE_SPEC` and `IMPL_PLAN`. The paths below are under `FEATURE_DIR`.

2. **Read the sources.**
   - spec.md: user stories, acceptance scenarios, edge cases, clarifications, and its `## Screens` and `## Screen questions` sections if it has them. Without a Screens section, take the screens from the user stories and acceptance scenarios that involve the UI.
   - When the plan exists (after `/speckit-plan`): plan.md, research.md, contracts/ and data-model.md. Each state the user can see in a state diagram needs a screen, and each decision the plan took replaces the guess the mock drew.
   - The app's code for the screens, menus and sheets the feature touches: their items, their loading, failure and empty branches, and the app's colours, type, spacing and radius. Never draw from screenshots or memory. Where spec.md or the plan changes a screen, they override the code.

3. **Write the inventory in your reply before any code.**
   - Screens, one line each, named with their state ("Chat, agent working"). Everything that looks different to the user is its own screen: an open menu, a popover, a sheet, a toast, sending, failed, empty, and a menu opened while work runs.
   - Transitions: screen, control, the screen it opens. When a control has nowhere to go, add a screen or mark it "not drawn" with the reason.
   - Flows: group the screens by user task, and within each flow say which screens are the steps of its main path and which are variations of a step (another state, or a menu or sheet opened from it). This becomes the layout (see "Laying out the flow map").
   - Where each piece of information is shown. Show each piece once (a usage ring and a bar in its popover, or a failure sentence and a warning icon, should not say the same thing twice).
   - The same for controls: one control per action on a screen, and no control that only opens the screen already shown (a Chat button on the chat screen).
   - In stage 2, also the parts and their states.
   - What you will not draw (unchanged states, screens outside this feature). Repeat it in the report.

4. **Write `mock/gen.py`** (edit it if it exists). Follow the structure of `.specify/extensions/screen-flow/examples/chat/gen.py`, a chat page with 24 screens: constants for the app's colours and sizes, each part as a function, and screens composed from the parts, so that a part cannot drift between screens. Keep its first lines, which import `Mock` from `.specify/extensions/screen-flow/scripts/python/screen_flow.py`.
   - `Mock(name, title, colors, font, css, created, size, sheet_width)`: `title` names the page in two to four words ("Chat mock"). `colors` holds `canvas`, `fg`, `muted`, `accent` and `border`. `css` holds the rules every screen and sheet relies on (`a.hot` and the like). `created` is the time you first make the mock, and stays fixed.
   - `m.screen(id, title, root, links)` for each screen. `links` holds `(control, "#target")` for each drawn transition, `(control, "#target", "back")` for one that closes or dismisses back to an earlier screen (an overlay's backdrop, Cancel, Done, a toast going away), and `(control, None, what happens)` for each one not drawn. The flow map draws tap arrows solid, back arrows dashed (hidden until the viewer turns them on), and "(by itself)" arrows dotted.
   - After writing the questions in step 5, return here to register each question once after the screens and before the stage 2 block or `m.build`, for example `m.question("SQ-9", "What happens if an upload fails?", screens=["Sending", "Failed"])`. Use the spec's ID and list all affected screen IDs in review order. Reserve the lowercase anchor (`sq-9`) for the question.
   - `m.build(flows, __file__)` at the end. `flows` lists `(flow title, grid)` in the order a user meets them; a grid is a list of rows, each a list of screen ids or `None` for an empty cell, written so that it looks like the map:

     ```python
     ("Reading and the header", [
         ["Chat",     "Chat-FoldOpen"],
         ["Chat-New", "Chat-Context"],
         [None,       "Chat-ModelMenu", "Chat-Switched"],
     ]),
     ```
   - **Stage 2** runs only when the user input asks for it (the parts, the layers, the tokens, a spec to build from), or when gen.py already calls `m.sheet` or `m.set_tokens`, which keeps it. Otherwise stop at stage 1: write none of the three below, and leave out the example's `data-name` attributes and the `name` arguments that write them. Say in the report that stage 2 can be asked for. Stage 2 adds, as one block after the screens and before `m.build` (in the example, from `COLORS` to `m.build`):
     - `m.set_tokens(intro, color, type, spacing, radius)`: `color` holds `(name, value, use)`, `type` holds `(role, size and weight)`, `spacing` and `radius` hold `(value, where it is used)`, and `intro` is a sentence on where the values come from.
     - `m.sheet(id, title, root, height)` for each part sheet.
     - `data-name="<layer name>"` on the outer element of each part and on its named children (see "Stage 2: parts, layers and tokens").
   - Write no comments in gen.py. What a screen shows belongs in the screen, and the decisions behind it belong in the inventory and the report, where a reviewer reads them.

5. **Write back to spec.md.**

   **Screens.** In the Screens table, set Mock to `[mock](mock/index.html#<screen id>)`, pointing at the screen in its default state. If spec.md has no Screens section, add one before its requirements. The heading starts with `## Screens` in any language; a translation may follow it (`## Screens（画面）`), since the build finds the table by this heading:

   | Screen | User stories | Visible states | Mock |
   |---|---|---|---|

   **Screen questions.** Whenever a screen, a state, a control, its wording or a transition needs a decision that spec.md (and the plan, once it exists) does not make, draw your best guess and add a row to a `## Screen questions` section right after Screens, with the same heading rule (`## Screen questions（画面の未決事項）`):

   | ID | Screen | Question | Drawn guess | FR / user story |
   |---|---|---|---|---|

   IDs run SQ-1, SQ-2, ... and keep their numbers across runs. List only real gaps: what spec.md answers is not one. When a question is answered (by the user, `/speckit-clarify` or the plan's research.md), draw the answer and delete the row from spec.md. Keep the call in gen.py with the same ID and add a short summary, for example `decision="Keep the images and offer Retry."`. Preserve decided questions on later runs and never reuse their IDs. Leave the section out when no question is open.

6. **Build** with `"${SPECKIT_PYTHON_EXECUTABLE:-python3}" FEATURE_DIR/mock/gen.py`. It writes `mock/index.html` and stops with an assertion when:
   - a screen's hot links and its `links` disagree
   - a link points at a screen that does not exist
   - a question repeats an ID, has no text, or names missing, repeated or no screens
   - a part sheet contains a link
   - a screen sits in no flow, or in two cells, or a flow is not a grid
   - `m.set_tokens` gets a key it does not take
   - spec.md has no Screens section, or its Mock column links a screen id that does not exist

   Fix gen.py or the table until it passes. The build also prints the Screens rows that link no mock. Give each of them a link unless it is system UI.

7. **Look at it.** If you can drive a browser, open `mock/index.html` and check:
   - The flow map shows every flow, side by side with its name, on opening (Shift+1 brings it back). Click a flow's name to zoom to it: its main path reads left to right, and each column holds one step with its variations below it. Point at a few screens: each arrow leaves the control the table names. A control that repeats on later screens of a flow (the header's buttons, the composer) shows its arrow only on the first of them until you point at the others. Click one screen: its arrows stay highlighted after the pointer leaves, until you click empty space or press Esc.
   - On Flows, check that the search field shows a real question ID and the total count including decisions. If there are no questions, it should say “Find a screen”. Open the field. Check that each question appears once with its location and any decision. Open a question link such as `#sq-9`, step through its screens and go Back. Search by number and by screen title, then use the arrow keys and Enter to visit a match.
   - Each screen shows nothing twice (the same information, or two controls for one action), and no text is cut so short that items can no longer be told apart.
   - Play on one screen, tap through a few controls, and tap outside one overlay.
   - In stage 2, open Components: nothing on the part sheets is clipped or overlapping, and clicking a part lists its layers under their names. Open Tokens.

   If you cannot drive a browser, say in the report that the rendering was not checked.

8. **Publish to Claude: only when you have Claude's Artifact tool.** Agents without it skip this step; `index.html` holds everything.
   - Publish `mock/index.html` as an Artifact page, as it is: the flow map, the tap table, Play, and in stage 2 the Components and Tokens pages, in one link. Later runs publish the rebuilt file to the same URL.
   - Publish a Design artifact only when the user input asks for one. Run `gen.py --canvas <scratch directory>` and publish `<scratch directory>/project/`: create it from the Design artifact type, send `canvas.json` and `Main.dc.html` in the first publish, and the rest in the second. Later runs publish the changed files to the same URL. It holds the same screens (and in stage 2 the part sheets and tokens) as boards on Flows, Components and Tokens pages, and Play follows the links, but it has no arrows. Edits made on its boards do not come back to gen.py: say so in the report, and make changes in gen.py.
   - Never write the Design artifact's files into the repository.

9. **Report:**
   - the path of `mock/index.html` (`#<screen id>` opens one screen alone) and the Artifact page's link, if one was published
   - the Design artifact's link, if one was published
   - the stage reached, and that stage 2 can be asked for if it was not done
   - the screen questions, one line each with a link such as `mock/index.html#sq-9`, for the user or `/speckit-clarify` to answer before `/speckit-plan` (before the plan), or the ones still open (after it)
   - the inventory decisions, such as the controls that had nowhere to go
   - what was not drawn
   - what was not checked

## Rules

### One source

gen.py is the only place the mock is changed. `index.html`, the Artifact page and the Design artifact are built from it, so an edit made to any of them is lost on the next build. Feedback on the page (an Artifact comment, a note in review) becomes a change to gen.py.

### Screens

- Phone screens are 390 × 844 unless the app targets another size (`size` in `Mock`).
- Draw in the app's colours, type, spacing and radius, taken from its code. Stage 1 still looks like the app; what it leaves out is the part catalogue, the layer names and the tokens page.
- A control that opens another screen is `<a class="hot" href="#<screen id>">`, and the `<a>` itself is styled as the control. Never put a `<button>` inside it, or the link stops working.
- For overlays (menus, popovers, sheets), make the dimmed backdrop an `<a>` back to the screen that opened the overlay, and mark that link `"back"`. A menu opened while work runs returns to the working screen. Put no links on the screen behind the backdrop: the backdrop blocks them on the device too, and listing them would bloat the table.
- For transitions without a tap (sent, upload finished, the agent asks), write "(by itself)" in the control column. Cover the screen with a transparent full-size `<a>` to the next screen, so that Play can follow the flow. If a screen has two or more such transitions, draw one and list the rest as not drawn.
- The tap table lists every control on every screen. List the controls that leave the mock (back to a list) or change nothing as not drawn.
- Lay out screens and parts with `display:flex`, `gap` and `padding` in inline styles, and position only overlays absolutely. In stage 2 the inspector reports these as auto layout; a plain block reports none.
- Shorten text only so far that what remains still tells items apart. A path drops whole folders from the middle and keeps its last folders (`~/workspace/…/webapp/dashboard`); it is never cut off at the end.
- Draw no fake status bar or keyboard. Leave the top inset empty, once: the topmost element (the header, or a banner above it) takes the inset as its top padding, and nothing below it adds the inset again.
- Hit areas are at least 44 × 44. Icon-only controls carry `aria-label`.
- Text contrast is at least 4.5:1. Use the muted colour, not the dim one, for explanatory text.
- When you borrow from another product, take only placement and interaction, not its logos or brand colours.

### Laying out the flow map

A reviewer reads the map to answer "how did the user get here, and what else can happen at this step?". Place each screen so that its position answers it. You place them, not the generator: which screen is a later step and which is another state of the same step is a matter of meaning that the links do not carry. These are the conventions designers use for screen flows in Figma (RATP Smart Systems, "How user flows became the core of our powerful filing system in Figma", 2022; goodpractices.design, "Organisation"; Figma Help Center, "Use sections in prototyping"):

- **One flow per user task** (reading, sending, attaching, ...), named by the task in a few words, as Figma's sections group the frames of one user flow. The generator frames each flow, writes its name over the map at a size that stays readable when zoomed out, and places the flows in reading order, wrapped to about the shape of a screen. List them in the order a user meets them.
- **Left to right means later.** The first row is the flow's main path, one column per step, starting at its entry screen on the left.
- **Top to bottom means another state of the same step, never later.** Below a screen, in its column, put the same screen in another state (empty, loading, failed) or a menu, popover or sheet opened from it.
- **A branch continues on its own row.** What follows a variation sits to its right (Model menu, then Model switched). Use `None` to leave cells empty so that each step keeps its column.
- **Distance shows relation**: the generator puts the variations of a step closest, steps further apart, and flows in separate frames. Do not add spacing of your own.
- **A control that repeats is drawn once per flow.** When the same control, in the same place on the screen, opens the same screen from several screens of a flow (a header button, the composer), the map draws its arrow on the first of them in reading order, and the others show theirs when pointed at or selected. This is Figma's handling of matching interactions and RATP's rule 5, "specify a recurring interaction only once". The scope is one flow, so that zooming to a flow still shows every transition that leaves it. Give a repeated control the same name in `links` on every screen, so that the map recognises it.
- Each screen sits in one cell. A screen that several flows reach sits in the flow where it first happens; arrows from the other flows lead to it.
- Arrows that run right to left within a flow are the hard ones to follow. A loop back (answer the question, work resumes) is fine; when many arrows run backwards, reconsider which screens are steps and which are variations.

### The page

The viewer behaves like Figma because the people who review designs already know Figma, and need nothing explained.

- The page has a tab per Figma-like page: Flows (the map, then the tap table), and in stage 2 Components and Tokens. They are sections of the one file, so reading `index.html` from the top still gives everything in order.
- The flow map, its arrows, selection, zoom, Play and the inspector come from `screen_flow.py`. gen.py's `css` styles the screens and sheets and never the `sf-` classes; the build stops when it does.
- When the page itself needs another behaviour, say so in the report rather than editing the copy under `.specify/extensions/`, which a reinstall replaces.

### Stage 2: parts, layers and tokens

- **Part sheets.** One sheet per part, with each state in its own cell and a one-line caption. No links. The sheet's opening sentence says what a value alone cannot: how one size follows from another (a corner radius equal to the inset plus the inner radius), hit areas, what grows and what stays fixed. The page lays the cells out to its width; `height` sizes the Design artifact's board, so it must exceed the content there.
- **Layers.** Put `data-name` on the outer element of each part; the outermost named element is the part the inspector shows. Name the children a developer would look for ("Controls", "Send"). Unnamed elements show as Figma does: a text layer by its text, others as Frame, Icon or Rectangle; `aria-label` serves as a name too.
- **Values.** The inspector shows width, height and how each is set (fixed, hug or fill), auto layout, padding, gaps, fill, stroke, radius, text and the inline CSS, read from the drawing. So keep every size as a constant in gen.py, used by the screens and the parts alike, and let the drawing carry the spec rather than writing it out again.
- **Concentric corners.** When a rounded container holds a rounded child in its corner, the container radius equals the inset plus the child radius (a circle's radius is half its diameter). Assert this in gen.py. If the top and bottom corners hold different children, add inset until both hold.
- **Tokens.** Use the app's own tokens even when the organisation has a default design system, and say so in the report. The inspector names a colour by its token when the values match.