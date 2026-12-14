## Design diagrams (design-diagrams preset)

Apply these rules while writing the Phase 1 artifacts, before the Completion Report. They add diagrams to the files Phase 1 already writes; create no other files. Write every diagram as a Mermaid code block so it renders on GitHub and stays diffable.

### Draw only what this change touches

- In an existing codebase the code is the source of truth for what already exists. Draw an entity, state, flow or system only when this feature adds or changes it, or when a reader needs it to follow the change. For each existing part you draw, name the file that defines it.
- When a diagram would be empty for this feature, leave it out and write one line saying why (for example, "No entity has a lifecycle in this feature").

### data-model.md

1. Find the system's data model first. When the constitution or the repo names a system-wide ERD file, that file is the source: read it and its reading guide, and draw only the stored tables this feature adds, changes or reads. Copy their names, relationship lines and attribute lines (type, PK/FK/UK and the quoted constraint notes) from that file, and its `classDef`/`class` lines for the tables drawn. Never rename a table or column after a screen label. When there is no such file, draw a logical ERD from the spec's Key Entities. Use crow's-foot multiplicities, put each attribute on its own line, and put a Mermaid `%%` comment only on a line of its own.
2. Directly under the diagram, write one line naming the tables this feature adds and the ones it changes, with the columns. When the system ERD is a separate file, the same change is a task that edits that file, so the file stays the source.
3. When the schema that runs today differs from the system ERD (a rewrite in progress), add a table after the diagram: each system-ERD table this feature uses, the table that holds it today, and what this feature does there.
4. The ERD holds what is stored. An API response, a view model or a screen's local state is not an entity: describe it in a field table whose Source names the table and column of each field, or says how it is derived.
5. After the diagram, give each table this feature adds or changes a field table:

   | Field | Type | Required | Source | Notes |
   |---|---|---|---|---|

   Source is one of: user input, derived, external (name the system), default. Do not store a derived field; say how it is derived instead.
6. For each entity with a lifecycle, add a `stateDiagram-v2`. Label every transition with its cause: a user story, an FR ID, an event or a timer. Every state must be reachable, and every state that is not final must have a way out. When the system ERD names the states (a quoted note such as "draft submitted approved"), use exactly those states.
7. An app with no database of its own (a mobile or desktop client) draws what it holds (settings, drafts, caches) and the shape of the records it reads from other systems as its entities.

### contracts/

- For each flow that crosses a boundary (network, another process, an OS service), put a `sequenceDiagram` in that contract's file. Show whether each call is synchronous, its timeout, and what happens when it fails.

### plan.md

- If the feature adds or changes an external system or a deployable unit, add a context diagram (`flowchart`, C4 level 1 or 2) under Technical Context.
### spec.md: screens

The screens belong to spec.md, which the screen-flow mock writes before the plan.

- If the feature adds or changes UI and spec.md has no `## Screens` section, add one before its requirements. Keep the heading `## Screens` in any language, with the translation after it (`## Screens（画面）`): the screen-flow mock finds the table by this heading.

  | Screen | User stories | Visible states | Mock |
  |---|---|---|---|

  Visible states lists what the user can see change (for example: empty, loading, error, sending). Mock links the screen mock when one exists, otherwise "none".
- Answer each row of spec.md's `## Screen questions` in research.md, as a decision with its rationale, or mark it there as one the user must decide. Leave the rows in spec.md: the mock's run after the plan draws each answer and deletes its row.

### Done when (additional)

- [ ] data-model.md opens with an `erDiagram`, or one line saying why there is none
- [ ] every entity with a lifecycle has a `stateDiagram-v2` with labelled transitions
- [ ] every boundary-crossing flow has a `sequenceDiagram` with its failure path
- [ ] spec.md has a Screens section if the UI changes, and research.md answers or flags each screen question
