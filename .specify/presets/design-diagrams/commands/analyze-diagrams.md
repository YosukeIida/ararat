## Diagram consistency (design-diagrams preset)

Run this pass with the other detection passes and report its findings in the same table under the category "Diagrams".

- When a system-wide ERD file is named, every table in data-model.md's `erDiagram` has the same name, attributes and notes there, or is listed under the diagram as added; flag a renamed table, a dropped constraint note, and any API response, view model or screen state drawn as an entity.
- Every Key Entity in spec.md appears in the `erDiagram` in data-model.md, or in the system ERD it links, and every table the feature adds or changes has a field table.
- Every `stateDiagram-v2` transition names a cause (user story, FR ID, event or timer) that exists in spec.md or plan.md. Flag unreachable states and states that are not final but have no way out.
- Every user story that involves UI maps to at least one row of the Screens table in spec.md, and every Screens row names an existing user story.
- A row left in spec.md's `## Screen questions` is HIGH when tasks.md exists: the UI would be built on the mock's guess.
- Every boundary-crossing flow in contracts/ has a `sequenceDiagram` that shows a failure path.

Severity: a missing diagram for something the feature adds or changes is HIGH; every other diagram finding is MEDIUM.
