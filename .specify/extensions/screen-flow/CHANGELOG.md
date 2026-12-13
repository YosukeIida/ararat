# Changelog

## 0.4.0

- Register screen questions and decisions with `m.question`. On Flows, search by question number or screen title, then step through related screens. Links such as `#sq-9` zoom to a question on the map. Screen IDs still open Play.

## 0.3.0

- Stage 1 runs before `/speckit-plan`, from spec.md, and again after it. The Screens table lives in spec.md, and each decision the drawing needs that the spec does not make is written to spec.md's `## Screen questions` with the guess drawn. The build checks the Screens table in spec.md instead of plan.md. Pair with the design-diagrams preset 0.2.0.

## 0.2.1

- Play shows the screen's name and Close in white on the dark backdrop; on a light app they were dark on dark.
- A plan written in another language keeps the heading `## Screens`, with its translation after it.

## 0.2.0

- Two stages: stage 1 draws the screens in the app's look, the flow map and the tap table; stage 2, on request, adds the part sheets, the tokens (`m.set_tokens`) and layer names (`data-name`).
- The page is split into Flows, Components and Tokens tabs. Components has a Layers list and an Inspect panel like Figma's Dev Mode, which read each layer's size, auto layout, padding, gaps, colours, radius and text from the drawing.
- Removed: spec sheets (`m.sheet(..., "spec")`) and the page argument of `m.sheet`. The inspector replaces them.
- The Design artifact is published only on request, and its boards sit on the same three pages.
- A flow name longer than its frame ends in an ellipsis instead of running over the next flow's name.

## 0.1.0

- First release: the `speckit.screen-flow.mock` command, the `screen_flow.py` generator (index.html with a flow map that lays each flow out as steps left to right and their variations below, draws an arrow from each control to the screen it opens and a repeated control's arrow once per flow, and pans and zooms like Figma's canvas; an Artifact page and a Claude Design canvas when Claude publishes; all from one gen.py), and the chat example.
