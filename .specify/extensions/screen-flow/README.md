# Screen Flow Mock extension for Spec Kit

A [Spec Kit](https://github.com/github/spec-kit) extension that draws the screens of a feature as a mock you can tap through. It adds one command, `speckit.screen-flow.mock`.

Spec Kit's spec says what must work. This command draws the screens and their states in two stages. Stage 1 runs before the plan, so the decisions the spec has not made come out as screen questions while they are cheap to change, and again after the plan to draw what it decided.

Stage 1, always:

- every state the user can see as its own screen (menus open, sending, failed, empty, ...), in the app's colours, type and layout
- a flow map, also called a wireflow: every screen with an arrow from each control to the screen it opens, as Figma draws prototype connections
- a table of where each tap goes, with the transitions the mock leaves out and why
- the screen questions: each decision the drawing needed and spec.md did not make, with the guess drawn, written back to spec.md for the user or `/speckit-clarify` to answer

Stage 2, when you ask for it:

- a sheet per part with its states side by side
- an inspector like Figma's Dev Mode: click a part to see its layers, and each layer's size, auto layout, padding, gaps, colours, radius and text
- the tokens: colours, type, spacing and radius

## What you get

```
specs/<feature>/mock/
├── gen.py       the source: the app's values, parts as functions, screens, links, and in stage 2 part sheets and tokens
└── index.html   one page that opens in any browser, no server
```

`index.html` opens on Flows, the flow map, a canvas fitted to the window. Each flow (one user task) is a named frame: its main path runs left to right, one column per step, and below each step sit its other states and what opens from it, as designers lay out screen flows in Figma. Click a flow's name to zoom to it. Drag or scroll to move around it, pinch or Cmd/Ctrl + scroll to zoom at the pointer, and use Figma's shortcuts: Shift+1 fits everything, Shift+2 the selected screen, Shift+0 is 100%. Each arrow starts at the control you tap, and a control that repeats across a flow's screens (a header button, the composer) draws its arrow on the first of them, as Figma shows one of matching connections: solid for a tap, dotted for what the app does by itself, dashed for closing or going back (off until you turn it on). Pointing at a screen shows all of its arrows, with the control names; clicking a screen keeps them until you click empty space or press Esc. On the map a click selects a screen, as in Figma's prototype view; Play opens a screen alone, and there its controls move to the next screen. Below the map is the tap table. Opening a screen (`index.html#<screen id>`) shows it alone, and its controls open the next screen, so you can tap through the flow. The command links each row of spec.md's Screens table to its screen.

In stage 2 the page gains two tabs. Components lays out the part sheets between a Layers list and an Inspect panel, as Figma's Dev Mode does: click a part, or a layer in the list, to see its settings and its padding and gaps drawn over it (Shift+Enter selects the parent, Enter the first child, Esc clears). Tokens lists the colours, type, spacing and radius.

When the agent is Claude with the Artifact tool, the command also publishes `index.html` as an Artifact page. On request it publishes the same screens and sheets as a Design artifact, whose boards people can arrange and edit (without the arrows). Other agents produce `index.html` only, which holds everything.

### Find a question or screen

On Flows, the search field shows the first question ID and the total number of questions, including decisions (for example, **Screen or SQ-9 · 2 questions**). Focus it to see each question once, with its first flow and screen title. Type `sq-9`, `SQ-9`, `9` or part of a screen title. Use ↑ and ↓ to choose a match, Enter to zoom to it and Esc to dismiss the list. The screen gets a temporary outline. For a question with several screens, use the arrows beside **SQ-9 1/2** to cycle through them. Browser Back retraces the visits.

In `gen.py`, register questions before `m.build`. List screen IDs in review order. Keep the same number when the question is answered and add a short `decision` to mark it **Decided**.

```python
m.question("SQ-9", "What happens if an upload fails?", screens=["Chat-Sending", "Chat-UploadFailed"])
m.question("SQ-10", "Where can I open the terminal?", screens=["Chat-More"], decision="Use the More menu.")
```

Share `index.html#sq-9` for the first screen or `index.html#sq-9/2` for the second. The bar shows the question or its decision on one line. Hover over clipped text to read it in full. Screen links such as `#Detail` still open Play. Without questions, **Find a screen** searches titles.

## Install

Requires Spec Kit 1.4.0 or later in a project set up with `specify init`.

```bash
specify extension add --from https://github.com/YosukeIida/spec-kit-screen-flow/archive/refs/tags/v0.4.0.zip
```

Then run `/speckit-screen-flow-mock` (Codex: `$speckit-screen-flow-mock`) after `/speckit-specify` (or `/speckit-clarify`) and before `/speckit-plan`, answer its screen questions, and run it again after `/speckit-plan`; add "stage 2" (or ask for the parts or tokens) to go on to stage 2, and "Design artifact" to publish one. The extension registers optional `before_plan` and `after_plan` hooks, so the plan command offers both runs.

The generator is one Python file with no dependencies (Python 3.9 or later). It runs with `$SPECKIT_PYTHON_EXECUTABLE` when set, otherwise `python3`.

It pairs with the [design-diagrams preset](https://github.com/YosukeIida/spec-kit-preset-design-diagrams) 0.2.0 or later, whose plan answers each screen question in research.md and whose analyze flags one left open. Without the preset, the command still writes the Screens table and the screen questions to spec.md.

### Teams on several agents

Extensions reach only the active integration. With Spec Kit's documented team setup (commit `--integration none`, each member runs `specify integration switch <key>`), the switch renders this command into that agent's skills. `.specify/extensions/screen-flow/` holds the generator and the example, and is committed with the rest of `.specify/`.

## How it checks itself

`gen.py` stops with an assertion when the tap table and the links drawn on the screens disagree, when a link points at a screen that does not exist, when a part sheet contains a link, when a screen sits in no flow or in two cells, when a flow is not a grid, when `set_tokens` gets a key it does not take, or when spec.md has no Screens table or links a screen that does not exist.

Each question needs a unique `SQ-N` ID, a short question and at least one distinct, existing screen ID. The lowercase question anchor must be free.

## Example

`examples/chat/gen.py` is the chat page of an iOS client for coding agents: 24 screens, 4 part sheets and its tokens. Everything from `COLORS` to `m.build` is stage 2, with the `data-name` attributes on the parts; without them it is a stage 1 mock. Copy it into a project's `specs/<feature>/mock/` and run it to see the output.

## Why the page works this way

The command's "Laying out the flow map" holds the layout rules and their sources. These notes cover what the generator does on top of them, so that a change to `screen_flow.py` keeps the reasons. The code carries no comments.

- The viewer copies Figma (canvas, prototype connections, sections, shortcuts, Dev Mode's inspect panel) because the people who review designs already know Figma.
- Stage 1 runs before the plan. Requirements practice puts low-fidelity screens before the technical plan (SWEBOK v3, section 3.2; Wiegers, "In Search of Excellent Requirements"; BMAD runs UX before architecture). In a trial on a Rails admin app, stage 1 drawn from a spec alone listed 20 screen questions; the same spec planned without a mock left 11 of them to the implementer, decided 3 differently from the mock's guess, and recorded only 1 of the other 4 as a decision. 2 were already answered by the spec. The Screens table therefore lives in spec.md, written before the plan.
- Two stages because a review before a PoC needs the screens, states and transitions, not the part catalogue. In the 0.2.0 example, stage 1 alone is 81 % of the full gen.py, and 68 % of 0.1.0's, which also had hand-written spec sheets.
- gen.py is the only source. The Artifact page and the Design artifact are built from it, and an edit made there would not come back, so the command sends feedback to gen.py instead.
- Pages are sections of one file, shown one at a time by their tab, rather than separate files, so that an agent reading `index.html` from the top still meets everything in order. Their addresses start with `sf-`, which screen ids may not, and an address that names a screen or a sheet opens the page that holds it first. Figma's file guidance splits the same material into pages (Figma, "Team, folder, and file organization").
- The inspector reads each value from the drawing (the computed style and the inline CSS), so the spec cannot disagree with what is drawn. Version 0.1.0 had hand-written spec sheets instead; rebuilding the example showed two of their values wrong (the composer was not a vertical auto layout, and the + button's radius was 20, not 19).
- Flows are placed in reading order and wrapped to about the shape of a screen. Stacking the example's four flows in one column made the map twelve screens tall, and Fit showed it at 5 %; side by side it shows at 16 %.
- Flow names sit outside the scaled map at a constant size, as Figma draws section names, so they stay readable when zoomed out. A name longer than its frame ends in an ellipsis and shows whole on hover: an agent's long flow name ran over the next flow's name.
- An arrow enters a side edge of the screen it opens, never the top or bottom, which face the 56px gap to the next variation. An arrow to a screen in the same column loops through the gutter on its right. Arrows into one edge are spread along it.
- A repeated control is recognised by its name in `links`, its position in the screen's element tree and the screen it opens, which is how Figma matches interactions (same name, same hierarchy, same destination). Only taps are merged: each overlay's backdrop closes its own overlay. Merging across the whole map dropped every arrow of the example's More menu, which the Sending flow had reached first, so the scope is one flow.
- Pan and zoom are one `translate() scale()` on the map, as Figma's viewport works. CSS `zoom` changes layout and hit testing at every step. Safari reports a pinch as gesture events instead of Ctrl + wheel, so both are handled. Moving focus to a control off the view would scroll the clipped box, so that scroll is turned into a pan.
- Arrows are measured in the map's coordinates, so they move and scale with it. A screen opened in Play is fixed to the viewport, and the map is not drawn while its page is hidden, so measuring waits until either ends.
- The page keeps the app's own colours in every viewer theme and declares the matching `color-scheme`, so that scrollbars and checkboxes follow the app rather than the viewer's light or dark mode.

## Limits

- Whether the drawing matches the app and the spec is checked by the agent and by you, not by the generator.
- Tested with Spec Kit 1.4.8 and Claude Code, in Chromium. The Codex and Antigravity integrations receive the same text but have not been run, and Safari and Firefox have not been tried.

## License

MIT
