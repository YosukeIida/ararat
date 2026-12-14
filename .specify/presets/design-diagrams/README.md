# Design Diagrams preset for Spec Kit

A [Spec Kit](https://github.com/github/spec-kit) preset that makes `/speckit.plan` draw the diagrams a reviewer needs before building a change, and makes `/speckit.analyze` check them. Every diagram is a Mermaid block, so it renders on GitHub and diffs like text.

The preset appends to the core `speckit.plan` and `speckit.analyze` commands. It replaces no template, so it keeps working when Spec Kit updates its core commands.

## What it adds

| Artifact | Added by this preset |
|---|---|
| `data-model.md` | A logical ERD (`erDiagram`) of stored tables only. When the project names a system-wide ERD, the tables this feature uses are copied from it unchanged, and a rewrite in progress maps each to today's table. A field table per added or changed table with each field's source (user input, derived, external, default), field tables for API responses and screen state, and a `stateDiagram-v2` for each entity with a lifecycle, with every transition labelled by its cause |
| `contracts/` | A `sequenceDiagram` for each flow that crosses a boundary (network, another process, an OS service), including timeouts and the failure path |
| `plan.md` | A context diagram (`flowchart`) when the feature adds or changes an external system or a deployable unit |
| `spec.md`, `research.md` | A Screens table in spec.md (screen, user stories, visible states, mock link) when the UI changes, unless the screen-flow mock wrote it before the plan; an answer in research.md for each of spec.md's screen questions |
| `/speckit.analyze` report | A "Diagrams" category: entities missing from the ERD, core tables renamed or stripped of their notes, non-stored shapes drawn as entities, transitions without a cause, unreachable or dead-end states, open screen questions, UI stories without a screen, boundary flows without a failure path |

In an existing codebase the plan draws only what the change adds or changes, and names the file that defines each existing part it shows.

## Install

Requires Spec Kit 1.4.0 or later in a project set up with `specify init`.

```bash
specify preset add --from https://github.com/YosukeIida/spec-kit-preset-design-diagrams/archive/refs/tags/v0.2.0.zip
```

Spec Kit's scripts need a Python with PyYAML to resolve templates once any preset is installed. If `python3` on your machine lacks PyYAML, point Spec Kit at one that has it:

```bash
uv tool install specify-cli
export SPECKIT_PYTHON_EXECUTABLE="$(uv tool dir)/specify-cli/bin/python"
```

### Teams on several agents

Presets reach only the active integration. Spec Kit's documented team setup works with this preset: commit the project with `--integration none`, and let each member run `specify integration switch <key>` (`claude`, `codex`, `agy`, ...) in their own checkout, then `specify integration switch none` before committing. The switch renders the preset into that agent's skills.

## Limits

- The diagram checks run inside `/speckit.analyze`, so an LLM performs them. Nothing parses the Mermaid; render the diagrams (GitHub, or `mmdc`) to catch syntax errors.
- Tested with Spec Kit 1.4.8 and Claude Code. The Codex and Antigravity integrations receive the same text but have not been run.

## License

MIT
