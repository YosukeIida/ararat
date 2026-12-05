# Agent browsing: external coding agents in the owner's browser

Status: research note, 2026-12-05. Japanese translation: `agent-browsing.ja.md`. Nothing here is decided; the open owner decisions are in §10.

## 1. Question

Arc stops working on 2026-12-22 (announced 2026-10-22; development stopped in 2025). Claude in Chrome, Anthropic's extension that lets Claude work in a signed-in browser, is supported only in Google Chrome, not in other Chromium browsers. An Arc user who drives agents from a terminal therefore has no first-party way to let an agent work in their own browser and pick up where it left off.

The owner wants Ararat to let an external coding agent (Claude Code, Codex) work with the owner's sign-ins while the owner keeps browsing, and to let the owner take over the agent's pages inside Ararat's own workflow (sidebar, spaces) and hand them back.

The goal is that hand-off inside Arc's workflow, not novelty. §4 shows that several Arc successors already let agents drive them.

## 2. Constraints set by the owner (design discussion, 2026-11-11)

- The agent runs outside the browser (Claude Code, Codex). The browser contains no AI.
- The agent uses the owner's existing sign-ins. A separate agent profile was rejected because it doubles every sign-in.
- Google Chrome is not used.
- What the agent borrows must be scoped: which profile, which origins, and whether it may submit or send.

## 3. Approaches today

| Kind | Examples | Agent | Sign-ins | Connection |
|---|---|---|---|---|
| Agent-only browser | a browser launched by agent-browser; the Claude and Codex app browsers; Browserbase | outside, or in the app | separate | CDP, or app-internal |
| Attach to the user's Chrome | browser-harness; Chrome DevTools MCP `--autoConnect`; agent-browser `--cdp` | outside | the user's | CDP (Chrome DevTools Protocol, the debugging protocol) |
| Extension | Claude in Chrome (Google Chrome only) | outside | the user's | extension APIs |
| AI browser | Comet, Dia | built in (the vendor's) | the user's | built in |
| Browser built for sharing with agents | ego lite (§5) | outside | the user's, per profile | the `ego-browser` CLI over a native bridge |

In the attach kind the browser does not know an agent exists. It has no notion of an agent's tab, no hand-off, and the agent's tabs mix with the user's.

## 4. Arc successors that already let agents drive them

byearc.com lists 106 Arc successors (checked 2026-12-05); several state MCP servers or agent features. The ones read for this note are below. Unless noted, the rows are the makers' own statements, not checked against a build.

| Browser | Engine, licence | Connection | Where the agent works | Hand-off | Scoping |
|---|---|---|---|---|---|
| Arx | Helium-derived Chromium under a native Swift UI; GPL-3.0 (`CaptureContext/arx-browser`); public beta 1.0.0, macOS 27 | local MCP server; the `arx` command writes the client config; the connection waits for approval in Arx | "the spaces it can see" | "When a site asks for a password, the assistant hands the page to you." | grants by capability; "Always ask" / "Ask before removing" / "Never ask"; a 15-minute pass |
| BrowserOS (neo) | Chromium fork crediting ungoogled-chromium; AGPL-3.0 | MCP at `127.0.0.1`; connects to local agents automatically | "Signed in as you"; "Every agent gets its own tab group" (a caption says it opens and selects the group) | "Stuck at a login? neo notifies you, you help, the agent carries on." | not stated |
| Flecha | Chromium 158 fork; MIT; 0.1.6 (2026-11-23); Arc-style sidebar and Spaces | MCP on `127.0.0.1` behind a token, off until enabled | the user's tabs; "The sidebar shows what the agent is doing" | not stated | the bridge is on or off |
| Yab | Apache-2.0 (architecture §1) | MCP and other interfaces for external agent clients | agent tabs | not recorded | confirmation for consequential actions; an agent's tabs are not synced (`yab-feature-gap.md`, `yab-sync.md`) |
| Tangent | de-Googled Chromium, Rust GPUI UI; alpha waitlist | built-in MCP server, full CDP | not stated | not stated | "per-agent, per-site, revocable" (marketing copy) |
| Journey | engine not stated; beta | MCP for Claude Code, Cursor and Codex; CDP on `localhost:9222` when enabled | not stated; private windows are closed to agents | not stated | the agent does not press publish |

Not read: Meridian (its listing returned 503), Yab's current manual (the Yab row comes from Ararat's earlier Yab research), and the code in the Arx, Flecha and BrowserOS repositories.

An Arc-style browser that agents can drive is therefore not new. What may still differ is listed in §8, and none of it is verified.

## 5. ego lite

Read from its public docs, changelog, compare pages, terms and privacy policy, and the MIT repository `citrolabs/ego-lite` at `1d6c2e61c99f445f97c5ab1e91b47ee86f207ff9`.

- **Product.** A Chromium browser from CITRO LABS PTE. LIMITED (Singapore) for macOS and Windows, 0.6.4.31 (2026-12-04). The vendor describes it as a browser "where you and your AI agents work in parallel".
- **Terms (checked 2026-12-05).** Citro keeps all rights in its products, limits use to personal and non-commercial use, and bars reverse engineering except where law permits it. Ararat therefore uses only the published docs and the MIT repository, and does no analysis of the app, static or otherwise.
- **What is open.** The MIT repository holds the agent-side JavaScript runtime and the skill. The browser and the `ego-browser` CLI that hosts the runtime come with the closed app.
- **Agents.** An agent reads the `ego-browser` skill and sends one JavaScript program that calls snapshot, click, fill and goto, run in one pass. Raw CDP is available through `page.cdp()` and `task.cdp()`.
- **Space.** "A group of pages inside ego(lite)" that "organizes the task and its control state". It is not a window, a profile or a headless browser. The user can switch in to watch or take control; the agent calls `handOff()` at sign-in, CAPTCHA or 2FA; tabs the user opened are protected from the agent.
- **A Space is not an authorization boundary.** Spaces share the profile's cookie jar with the user's tabs and with each other. The docs say not to treat a different Space name "as proof of a separate login, a different Profile, or restricted website permissions". The skill's own docs say a profile-wide cookie clear from an agent space reaches all 3,478 cookies across 1,161 domains. Sign-in separation exists only per profile.
- **Restrictions.** No per-origin limit and no confirmation before send as product features. Cookie reads over CDP are blocked by default since 0.6.4.22 (an about:flags switch re-enables them). The privacy policy says agents cannot read saved passwords, authentication cookies or session tokens. Profile-wide commands such as `Network.clearBrowserCookies` still go through.
- **Background work.** 0.6.4.22 fixed agent pages being throttled after the window switched to another Space; the system does not sleep while an agent task runs; an agent Space closes after 30 minutes without a command; the CLI can launch the app.
- **Snapshot.** Built inside the engine instead of by a script injected into the page; the docs show a cross-origin iframe and an open shadow root, and call these "controlled cases".
- **Sign-ins.** First-run import copies tabs, bookmarks, passwords, extensions, cookies and profiles from Chrome (other browsers, including Arc, are listed as sources). The docs say import does not keep both browsers' sessions continuously synchronized, and each re-import creates a new profile.
- **Benchmark.** The README claims 47–63% faster runs on 31 tasks; the vendor ran it. No third-party reproduction was found.

## 6. The essence, from `docs/native-bindings-api.md`

The browser, not the agent, owns:

- **Task spaces bound to one profile.** `createTaskSpace(name, profileId)` creates an agent-owned space in that profile.
- **An owner per space.** `ownership` is `agent` or `user`. `claimTaskSpace` can take over a user's space; the docs say the caller must have the user's approval first.
- **A control state machine.**

  ```
  agent in control ──handOffTaskSpace()───► user in control (the browser refuses the agent's calls)
  agent in control ◄──takeOverTaskSpace()── user in control
  agent in control ──completeTaskSpace()──► the space stays, owned by the user
  agent in control ──closeTaskSpace()─────► the space and its tabs are removed
  ```

- **A CDP gate.** `sendCDPMessage` sends only when the selected space is owned by the agent. While a space is handed off, tab creation, listing, snapshot and raw CDP are refused by the browser.
- **Progress text.** `setAgentTaskState(text)` shows what the agent is doing.

The engine snapshot and the JavaScript runtime are improvements around this core, not part of it.

## 7. Mapping onto Ararat

ego lite's Space is not Arc's space. In Ararat it is an agent task inside an Arc space:

```
Ararat window
├─ space "Research" (profile: Work)        ← Arc's space, bound to a profile
│  ├─ Pinned, Favorites
│  ├─ Today (the owner's tabs)
│  └─ agent task "check submissions" (owner: agent)   ← ego lite's Space
│     ├─ p1
│     └─ p2
└─ space "Personal" (profile: Personal)
   └─ Today
```

Because each space belongs to a profile, choosing the space hands the agent exactly one profile, which ego lite leaves to an optional argument.

The invariant for the owner's workflow: the agent never moves the window's selection, focus, the owner's Today, or the space shown.

**Covered by existing rules**

- Selection (§5.1): a background Open gets no selection stamp; an Engine-caused strip updates state without changing the selection; a selection outside the space the window shows is not recorded. Agent-task tabs go through these paths.
- One admission policy before every mutation, as the private workspace has (§5.3). Agent ownership becomes one more condition there.
- One Chrome `Browser` per profile in a window (§4.6).

**Unknown**

- **Tab creation.** `adopt` in `core/ararat-core/src/live.rs` puts a tab without an item at the end of the shown space's Today. A tab an agent creates through raw CDP would land in the owner's Today. Agent tabs must be created by core commands and marked so that adoption skips them.
- **The CDP gate.** At the pinned Chromium, `content::DevToolsManagerDelegate` has `AllowInspectingTarget`, `HandleCommand`, `ClientAttached` and `RemoteDebuggingTargets`. Showing only agent-owned tabs and refusing cookie reads look possible there; nothing is built or compiled.
- **Rendering pages that are not shown.** Ararat marks non-shown `WebContents` hidden (§4.6). `WebContents::IncrementCapturerCount` keeps a hidden `WebContents` rendering. ego lite's changelog mentions keeping "active page capture" while an agent occupies a space, which may be the same mechanism (inference). It costs power.
- **Input into pages that are not shown.** In Ararat's Chromium 157 work, IME composition and commit were dropped when the renderer widget had no focus. Whether Japanese text can be entered into a non-shown agent page needs checking.

**Hard**

- **Confirmation before send.** Form submissions and POST navigations can be caught; a page script's `fetch` cannot, in general.
- **Authority.** Inside an allowed origin the agent acts with the owner's cookies, because cookies attach per origin, not per tab owner.

## 8. Where Ararat could differ (unverified)

None of these is confirmed absent from the browsers in §4. Each must first be checked in their source (Arx, Flecha, BrowserOS and Yab are open source).

- The agent works in background tasks without taking the window's selection or focus. The BrowserOS caption says its agent opens and selects its group.
- Several agent tasks run at once.
- One profile per task, through Arc's space–profile binding.
- The ownership state machine is enforced by the browser at the CDP gate, not by the agent's instructions.
- Hand-off and take-over happen in the sidebar, in Arc's workflow.

## 9. Smallest end-to-end version, then layers

1. Agent tasks with an owner in the core, shown in the sidebar; agent tabs created by core commands; a CDP endpoint limited to the task's tabs.
2. Hand-off and take-over, with a notice that does not take focus.
3. Rendering and input for agent pages that are not shown.
4. A per-task origin allowlist; agent tabs kept out of history and autofill; confirmation before submit.

## 10. Owner decisions

- **Connection shape.** (a) A CDP-compatible endpoint, so agent-browser and browser-harness work unchanged except for tab creation and `Target.*` commands; (b) an explicit task API (create, hand off, take over) with CDP inside it, as ego lite does; (c) an MCP server, as Arx, BrowserOS and Flecha do. Lean: (b), issuing a CDP endpoint per task so existing CDP tools can work inside one task (not checked).
- **Code reuse.** `AGENTS.md` ("Other projects") allows reuse where the licence allows it, with the project's LICENSE and NOTICE under `third_party/<project>/`. Candidates: Arx (GPL-3.0), Flecha (MIT), Yab (Apache-2.0), the ego lite runtime (MIT). BrowserOS is AGPL-3.0: GPL-3.0 §13 allows combining it, but the AGPL terms then apply to that part. ego lite's app is never analysed.
- **Persistence and sync of agent tasks.** Whether they survive relaunch and whether they sync. Yab does not sync an agent's tabs.
- **Order of work.** Daily use needs an update path and a URL reputation check first (§4.9), and Arc stops on 2026-12-22.

## 11. Not verified

- ego lite was not installed: Arc import contents, whether the app quits when idle, and the speed claims were not checked.
- The Chromium hooks in §7 were found in the source only, not built.
- The code of Arx, Flecha, BrowserOS and Yab was not read.
- Patents were not checked.

## Sources

- ego lite: https://github.com/citrolabs/ego-lite (at `1d6c2e61c99f445f97c5ab1e91b47ee86f207ff9`: README, `docs/native-bindings-api.md`, `package/ego-browser/skill-body/SKILL.md`, `skills/ego-browser/references/clearing-state.md`, `docs/local-runtime-development.md`), https://lite.ego.app/document/en/docs/space, https://lite.ego.app/document/en/docs/product-introduce, https://lite.ego.app/document/en/docs/multiple-profiles, https://lite.ego.app/document/en/docs/snapshot, https://lite.ego.app/document/en/docs/claude-code, https://lite.ego.app/document/en/docs/custom-agent-harness, https://lite.ego.app/terms, https://lite.ego.app/privacy, https://lite.ego.app/changelog
- Arc's end: https://techcrunch.com/2026/10/22/arc-browser-sunsets-december-22-as-the-browser-company-doubles-down-on-dia/, https://byearc.com/browsers/arc
- Claude in Chrome: https://support.claude.com/en/articles/12012173-get-started-with-claude-in-chrome
- Arc successors: https://byearc.com/, https://arxbrowser.net/, https://github.com/CaptureContext/arx-browser, https://github.com/browseros-ai/BrowserOS, https://flecha.dev/, https://github.com/lucianodiisouza/flecha-browser, https://tangent.place/, https://journey.pulse-it.kr/
- Chrome DevTools MCP: https://developer.chrome.com/blog/chrome-devtools-mcp-debug-your-browser-session
