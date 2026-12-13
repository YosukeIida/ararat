---
name: speckit-plan
description: Execute the implementation planning workflow using the plan template
  to generate design artifacts.
argument-hint: "Optional guidance for the planning phase"
compatibility: Requires spec-kit project structure with .specify/ directory
metadata:
  author: github-spec-kit
  source: preset:design-diagrams
  version: 0.2.0
user-invocable: true
disable-model-invocation: false
---

# Speckit Plan Skill

## User Input

```text
$ARGUMENTS
```

You **MUST** consider the user input before proceeding (if not empty).

## Pre-Execution Checks

**Check for extension hooks (before planning)**:
- Check if `.specify/extensions.yml` exists in the project root.
- If it exists, read it and look for entries under the `hooks.before_plan` key
- If the YAML cannot be parsed or is invalid, do not skip silently: tell the user that `.specify/extensions.yml` could not be read (include the parser error) and that no hooks were checked, including any mandatory (`optional: false`) hooks registered there, then continue normally
- Filter out hooks where `enabled` is explicitly `false`. Treat hooks without an `enabled` field as enabled by default.
- For each remaining hook, do **not** attempt to interpret or evaluate hook `condition` expressions:
  - If the hook has no `condition` field, or it is null/empty, treat the hook as executable
  - If the hook defines a non-empty `condition`, skip the hook and leave condition evaluation to the HookExecutor implementation
- When constructing command invocations from hook command names, replace dots (`.`) with hyphens (`-`). For example, `speckit.git.commit` → `/speckit-git-commit`.
- For each executable hook, output the following based on its `optional` flag:
  - **Optional hook** (`optional: true`):
    ```
    ## Extension Hooks

    **Optional Pre-Hook**: {extension}
    Command: `/{command}`
    Description: {description}

    Prompt: {prompt}
    To execute: `/{command}`
    ```
  - **Mandatory hook** (`optional: false`):
    ```
    ## Extension Hooks

    **Automatic Pre-Hook**: {extension}
    Executing: `/{command}`
    EXECUTE_COMMAND: {command}

    Wait for the result of the hook command before proceeding to the Outline.
    ```
    After emitting the block above you MUST actually invoke the hook and wait for it to finish before continuing. Run it the same way you would run the command yourself in this agent/session (the invocation may differ from the literal `{command}` id shown above, e.g. a skills-mode agent runs it as `/skill:speckit-...` or `$speckit-...`). Emitting the block alone does not run the hook.
- If no hooks are registered or `.specify/extensions.yml` does not exist, skip silently

## Outline

1. **Setup**: Run `.specify/scripts/bash/setup-plan.sh --json` from repo root and parse JSON for FEATURE_SPEC, IMPL_PLAN, FEATURE_DIR, BRANCH. For single quotes in args like "I'm Groot", use escape syntax: e.g 'I'\''m Groot' (or double-quote if possible: "I'm Groot").

2. **Load context**: Read FEATURE_SPEC and `.specify/memory/constitution.md`. Load IMPL_PLAN template (already copied).

3. **Execute plan workflow**: Follow the structure in IMPL_PLAN template to:
   - Fill Technical Context (mark unknowns as "NEEDS CLARIFICATION")
   - Fill Constitution Check section from constitution
   - Evaluate gates (ERROR if violations unjustified)
   - Phase 0: Generate research.md (resolve all NEEDS CLARIFICATION)
   - Phase 1: Generate data-model.md, contracts/, quickstart.md
   - Re-evaluate Constitution Check post-design

## Mandatory Post-Execution Hooks

**You MUST complete this section before reporting completion to the user.**

Check if `.specify/extensions.yml` exists in the project root.
- If it does not exist, or no hooks are registered under `hooks.after_plan`, skip to the Completion Report.
- If it exists, read it and look for entries under the `hooks.after_plan` key.
- If the YAML cannot be parsed or is invalid, do not skip silently: tell the user that `.specify/extensions.yml` could not be read (include the parser error) and that no hooks were checked, including any mandatory (`optional: false`) hooks registered there, then continue to the Completion Report.
- Filter out hooks where `enabled` is explicitly `false`. Treat hooks without an `enabled` field as enabled by default.
- For each remaining hook, do **not** attempt to interpret or evaluate hook `condition` expressions:
  - If the hook has no `condition` field, or it is null/empty, treat the hook as executable
  - If the hook defines a non-empty `condition`, skip the hook and leave condition evaluation to the HookExecutor implementation
- When constructing command invocations from hook command names, replace dots (`.`) with hyphens (`-`). For example, `speckit.git.commit` → `/speckit-git-commit`.
- For each executable hook, output the following based on its `optional` flag:
  - **Mandatory hook** (`optional: false`) — **You MUST emit `EXECUTE_COMMAND:` for each mandatory hook**:
    ```
    ## Extension Hooks

    **Automatic Hook**: {extension}
    Executing: `/{command}`
    EXECUTE_COMMAND: {command}
    ```
    After emitting the block above you MUST actually invoke the hook and wait for it to finish before continuing. Run it the same way you would run the command yourself in this agent/session (the invocation may differ from the literal `{command}` id shown above, e.g. a skills-mode agent runs it as `/skill:speckit-...` or `$speckit-...`). Emitting the block alone does not run the hook.
  - **Optional hook** (`optional: true`):
    ```
    ## Extension Hooks

    **Optional Hook**: {extension}
    Command: `/{command}`
    Description: {description}

    Prompt: {prompt}
    To execute: `/{command}`
    ```

## Completion Report

Command ends after Phase 1 design. Report branch, IMPL_PLAN path, and generated artifacts.

## Phases

### Phase 0: Outline & Research

1. **Extract unknowns from Technical Context** above:
   - For each NEEDS CLARIFICATION → research task
   - For each dependency → best practices task
   - For each integration → patterns task

2. **Generate and dispatch research agents**:

   ```text
   For each unknown in Technical Context:
     Task: "Research {unknown} for {feature context}"
   For each technology choice:
     Task: "Find best practices for {tech} in {domain}"
   ```

3. **Consolidate findings** in `research.md` using format:
   - Decision: [what was chosen]
   - Rationale: [why chosen]
   - Alternatives considered: [what else evaluated]

**Output**: research.md with all NEEDS CLARIFICATION resolved

### Phase 1: Design & Contracts

**Prerequisites:** `research.md` complete

1. **Extract entities from feature spec** → `data-model.md`:
   - Entity name, fields, relationships
   - Validation rules from requirements
   - State transitions if applicable

2. **Define interface contracts** (if project has external interfaces) → `/contracts/`:
   - Identify what interfaces the project exposes to users or other systems
   - Document the contract format appropriate for the project type
   - Examples: public APIs for libraries, command schemas for CLI tools, endpoints for web services, grammars for parsers, UI contracts for applications
   - Skip if project is purely internal (build scripts, one-off tools, etc.)

3. **Create quickstart validation guide** → `quickstart.md`:
   - Document runnable validation scenarios that prove the feature works end-to-end
   - Include prerequisites, setup commands, test/run commands, and expected outcomes
   - Use links or references to contracts and data model details instead of duplicating them
   - Do not include full implementation code, model/service/controller bodies, migrations, or complete test suites
   - Keep this artifact as a validation/run guide; implementation details belong in `tasks.md` and the implementation phase

**Output**: data-model.md, /contracts/*, quickstart.md

## Key rules

- Use absolute paths for filesystem operations; use project-relative paths for references in documentation
- ERROR on gate failures or unresolved clarifications

## Done When

- [ ] Plan workflow executed and design artifacts generated
- [ ] Extension hooks dispatched or skipped according to the rules in Mandatory Post-Execution Hooks above
- [ ] Completion reported to user with branch, plan path, and generated artifacts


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
