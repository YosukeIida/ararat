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

Meridian's listing returned 503. The Yab row comes from Ararat's earlier research. §8 records the source survey of Arx, Flecha, BrowserOS and Yab.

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

## 8. Source survey of agent browsing and hand-off

The comparison is based on source at the commits below. ego lite is marked **docs only** because its browser is closed. **Inferred** marks behaviour deduced from the structure of the code or from documentation. None of the products was run for this survey.

| Browser | Selection and focus | Concurrent tasks | Hand-off and return | Scope | Connection |
|---|---|---|---|---|---|
| Arx | Ordinary tabs open in the background by default. Explicit tab/space selection or window focus can change the user's view. | Multiple client sessions and overlapping calls. Sign-in locks automation across the app. | Selecting an agent tab in the sidebar keeps it as the user's tab. Stop/Resume pauses a client. Sign-in has a separate approval and resume flow. | Per-client capability and profile/space/tab grants. Ordinary agent tabs live in the destination space's unpinned tabs. | stdio MCP helper over a local Unix socket. |
| Flecha | Opening defaults to foreground. Background is optional. Screenshot and several input tools select the target even if it was opened in the background. | Requests can overlap (inferred) and share the browser and sidebar activity indicator. Independent tasks are unverified. | Activity display. No takeover gate found in the tool dispatcher. | Shared token and access to regular tabs across Spaces, including tabs in separate cookie partitions. | Local HTTP MCP to an extension through a native messaging host. Extension uses per-tab CDP internally. |
| BrowserOS (neo) | MCP `tabs new` and SDK `context.newPage` open in the background. Cockpit Take over brings the target forward on the user's action. | Multiple sessions with separate page claims and tab groups. | Cockpit and an in-page bar resolve a help request on hand-back. SDK host takeover locks a tab. The MCP working overlay has its own interrupt and one-shot refusal. | Captured profile/context and optional window pin on scoped MCP paths. A tab-group claim tracks task ownership. | Loopback HTTP MCP with browser tools and a Playwright SDK path that also supports CDP. |
| Yab | MCP `open` leaves selection in place. Explicit `show` can switch spaces and present a tab. | Each external attach creates a session. A session is associated with its agent tabs. | Page input or Take Over pauses operations admitted by the tab-control check. Hand Back resumes them. | Own-tab limits for subagents and sealed tasks. Local agents can select sign-ins by space and may borrow user tabs under the browser's rules. | `yab mcp` over stdio to a same-user Unix socket. |
| ego lite (**docs only**) | Vendor says agent Spaces can work while the user keeps browsing. The focus invariant is unverified. | Vendor documents parallel tasks in separate Spaces, including across profiles. | Native API describes task-space user/agent control, refusal of task commands and CDP during hand-off, and completion that leaves the space with its user. | One existing profile per task space, with shared sign-ins within a profile. Some raw CDP commands have broader reach (§5). | `ego-browser` CLI to native Node bindings with task-selected CDP. |

### Arx

The MCP parser defaults `focus` to false. Before focusing a newly opened tab, Arx checks that the user's selection context still matches the one captured at the start. It appends the tab to the destination space's unpinned list. Explicit commands can select a tab, switch spaces or focus a window. [`AutomationTools.swift:695-705`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/services/Sources/BrowserMCPServer/AutomationTools.swift#L695-L705) [`AutomationCommands.swift:112-127`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/features/Sources/AppFeature/AutomationCommands.swift#L112-L127) [`AutomationCommands.swift:171-202`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/features/Sources/AppFeature/AutomationCommands.swift#L171-L202) [`AutomationManagement.swift:244-249`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/features/Sources/AppFeature/AutomationManagement.swift#L244-L249) [`AutomationManagement.swift:303-309`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/features/Sources/AppFeature/AutomationManagement.swift#L303-L309)

The stdio helper forwards to the app over a Unix socket. The listener tracks concurrent connections, and the page indicator tracks overlapping requests, including from different clients. A grant covers capabilities and selected profiles, spaces or tabs. A tab grant also binds the tab's location. Sign-in binds the requested origin to the live document. A general per-task origin allowlist was not found in the access check. [`BrowserMCPServer.swift:82-98`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/services/Sources/BrowserMCPServer/BrowserMCPServer.swift#L82-L98) [`AutomationGateway.swift:485-503`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/services/Sources/BrowserMCPServer/AutomationGateway.swift#L485-L503) [`LocalAutomationSocket.swift:66-100`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/services/Sources/BrowserAutomationClient/LocalAutomationSocket.swift#L66-L100) [`AutomationPresence.swift:95-155`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/features/Sources/AppFeature/AutomationPresence.swift#L95-L155) [`BrowserAutomation.swift:406-412`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/core/Sources/BrowserCore/BrowserAutomation.swift#L406-L412) [`BrowserAutomation.swift:1167-1223`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/core/Sources/BrowserCore/BrowserAutomation.swift#L1167-L1223) [`AutomationSignIn.swift:424-443`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/features/Sources/AppFeature/AutomationSignIn.swift#L424-L443) [`AutomationState.swift:956-984`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/features/Sources/AppFeature/AutomationState.swift#L956-L984)

Selecting an agent tab in the sidebar clears its agent attribution and removes it from agent cleanup. Grant checks still use the client's capability and scope. Stop and Resume change permission for the client across tabs. For sign-in, user approval starts an app-wide privacy lock and cancels outstanding work. After the user resumes, retained clients reconnect with fresh grants. [`AgentTabTidying.swift:116-130`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/features/Sources/AppFeature/AgentTabTidying.swift#L116-L130) [`AgentTabTidying.swift:451-466`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/features/Sources/AppFeature/AgentTabTidying.swift#L451-L466) [`BrowserAutomation.swift:363-403`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/features/Sources/AppFeature/BrowserAutomation.swift#L363-L403) [`AutomationSignIn.swift:43-91`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/features/Sources/AppFeature/AutomationSignIn.swift#L43-L91) [`AutomationSignIn.swift:140-147`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/features/Sources/AppFeature/AutomationSignIn.swift#L140-L147) [`AutomationSignIn.swift:176-209`](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/Packages/features/Sources/AppFeature/AutomationSignIn.swift#L176-L209)

### Flecha

The native host serves token-authenticated, stateless HTTP MCP and forwards independently numbered calls to the shell extension. **Inferred:** requests can overlap because each has its own HTTP transport and pending reply. The sidebar shows the latest action, with a short busy indicator on its tab. The dispatcher has no per-task identifier or hand-off state. [`agentServer.ts:33-73`](https://github.com/lucianodiisouza/flecha-browser/blob/368d778a9629413e2dbf07377b06c57ff2006a39/chromium/native-host/agentServer.ts#L33-L73) [`host.ts:117-144`](https://github.com/lucianodiisouza/flecha-browser/blob/368d778a9629413e2dbf07377b06c57ff2006a39/chromium/native-host/host.ts#L117-L144) [`nativeHost.ts:284-324`](https://github.com/lucianodiisouza/flecha-browser/blob/368d778a9629413e2dbf07377b06c57ff2006a39/chromium/shell/nativeHost.ts#L284-L324) [`nativeHost.ts:564-575`](https://github.com/lucianodiisouza/flecha-browser/blob/368d778a9629413e2dbf07377b06c57ff2006a39/chromium/shell/nativeHost.ts#L564-L575) [`app.ts:444-455`](https://github.com/lucianodiisouza/flecha-browser/blob/368d778a9629413e2dbf07377b06c57ff2006a39/chromium/shell/ui/app.ts#L444-L455)

`open_tab` activates by default. `activate_tab` and the foreground helper used by `screenshot` and several input tools can change selection. An omitted target defaults to the active tab. Tools accept tab IDs from the regular store across Spaces. The bridge is absent from incognito. A Space can use its own cookie partition, and the same bridge can address its tabs. No origin allowlist appears in the dispatcher. [`nativeHost.ts:292-385`](https://github.com/lucianodiisouza/flecha-browser/blob/368d778a9629413e2dbf07377b06c57ff2006a39/chromium/shell/nativeHost.ts#L292-L385) [`nativeHost.ts:387-435`](https://github.com/lucianodiisouza/flecha-browser/blob/368d778a9629413e2dbf07377b06c57ff2006a39/chromium/shell/nativeHost.ts#L387-L435) [`background.ts:232-263`](https://github.com/lucianodiisouza/flecha-browser/blob/368d778a9629413e2dbf07377b06c57ff2006a39/chromium/shell/background.ts#L232-L263) [`background.ts:563-567`](https://github.com/lucianodiisouza/flecha-browser/blob/368d778a9629413e2dbf07377b06c57ff2006a39/chromium/shell/background.ts#L563-L567) [`background.ts:1197-1212`](https://github.com/lucianodiisouza/flecha-browser/blob/368d778a9629413e2dbf07377b06c57ff2006a39/chromium/shell/background.ts#L1197-L1212)

### BrowserOS (neo)

At this revision both MCP and SDK tab creation request background tabs. This differs from the product caption in §4, which says the agent opens and selects its group. The service listens on loopback and mounts streamable HTTP MCP. It keeps multiple sessions, with page claims and group placement recorded for each task. The scoped browser API checks the captured profile and browser context, verifies a normal eligible window and can pin to one window. The reviewed admission rule filters reserved URL prefixes. A per-task web-origin allowlist or a task-tabs-only CDP endpoint was not established. [`tabs.rs:162-179`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/crates/browseros-mcp/src/tools/tabs.rs#L162-L179) [`context_op.rs:181-198`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/crates/neo-sdk/neo-playwright/src/page/context_op.rs#L181-L198) [`main.rs:330-343`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/apps/claw-server/src/main.rs#L330-L343) [`mod.rs:161-169`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/apps/claw-server/src/api/http/mod.rs#L161-L169) [`manager.rs:129-140`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/apps/claw-server/src/services/sessions/manager.rs#L129-L140) [`ownership_claims.rs:64-106`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/apps/claw-server/src/api/mcp/effects/ownership_claims.rs#L64-L106) [`tab_groups.rs:763-792`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/apps/claw-server/src/api/mcp/effects/tab_groups.rs#L763-L792) [`target.rs:198-234`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/crates/browseros-core/src/target.rs#L198-L234)

The Cockpit help flow records the page named by the agent. Take over focuses that tab and Hand back resolves the waiting request. The extension offers the same resolution from the page. The help tools instruct the agent to wait. The separate MCP working-overlay takeover interrupts in-flight actions and can refuse the next page-changing call while allowing reads. In the Neo SDK host, a takeover acquires a tab lock before exposing control and lifts it after restoring the display. The dispatch policy refuses gated calls while the lock is held, including enabled raw `neo.cdp`. The Cockpit help action reviewed here calls focus and resolve. Its use of the SDK host lock was unverified. [`service.rs:633-672`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/apps/claw-server/src/api/mcp/service.rs#L633-L672) [`cockpit.hooks.ts:59-98`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/apps/claw-app/screens/cockpit/cockpit.hooks.ts#L59-L98) [`takeover.content.ts:31-70`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/apps/claw-app/entrypoints/takeover.content.ts#L31-L70) [`mod.rs:187-195`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/apps/claw-server/src/services/page_hold/mod.rs#L187-L195) [`mod.rs:491-524`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/apps/claw-server/src/services/page_hold/mod.rs#L491-L524) [`person_control.rs:10-33`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/apps/claw-server/src/api/mcp/guards/person_control.rs#L10-L33) [`takeovers.rs:397-424`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/crates/neo-sdk/neo-takeover/src/takeovers.rs#L397-L424) [`takeovers.rs:571-586`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/crates/neo-sdk/neo-takeover/src/takeovers.rs#L571-L586) [`takeover_lock.rs:57-93`](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/packages/browseros-agent/crates/neo-sdk/neo-server/src/host/takeover_lock.rs#L57-L93)

### Yab

`yab mcp` reads stdio and forwards requests to the running browser. The browser checks the socket peer's UID. Each external attachment registers a distinct session. Creating an agent tab appends it and starts navigation without selecting it. An explicit `show` can bring a tab forward or switch spaces, with restrictions for unattended tasks and subagents. [`main.swift:31-36`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/main.swift#L31-L36) [`Mcp.swift:328-348`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/Mcp.swift#L328-L348) [`Mcp.swift:714-729`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/Mcp.swift#L714-L729) [`Bench.swift:295-309`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/Bench.swift#L295-L309) [`Agents.swift:921-932`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/Agents.swift#L921-L932) [`Browser.swift:5689-5705`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/Browser.swift#L5689-L5705) [`AgentBenchPage.swift:461-494`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/AgentBenchPage.swift#L461-L494)

The tab's agent controls and menu offer Take Over and Hand Back. User input can also put a tab under user control. Yab records a tab ID in the driving set, and the tab-control check rejects operations that require control until the ID is removed on hand-back. Requests that ask the user for help have their own waiting state. [`AgentDock.swift:414-431`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/AgentDock.swift#L414-L431) [`AgentDock.swift:677-697`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/AgentDock.swift#L677-L697) [`AgentFace.swift:120-165`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/AgentFace.swift#L120-L165) [`AgentBench.swift:246-275`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/AgentBench.swift#L246-L275)

An external agent may name a space when it opens a tab. Yab can also choose a space by where the site is signed in. The tab uses that space's website-data store. That choice is per open. Yab excludes private tabs and applies additional rules to user tabs, subagents and sealed tasks. The separate assistant-grant path can limit an assistant to one space. Tab IDs identify browser-native commands. A task-wide origin allowlist for local MCP sessions was not established. Agent tabs are filtered out of the sync row. [`Bench.swift:607-626`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/Bench.swift#L607-L626) [`Bench.swift:2619-2651`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/Bench.swift#L2619-L2651) [`Browser.swift:5692-5705`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/Browser.swift#L5692-L5705) [`AgentBench.swift:251-311`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/AgentBench.swift#L251-L311) [`AssistantTabSpace.swift:4-19`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/AssistantTabSpace.swift#L4-L19) [`SyncCenter.swift:2055-2061`](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/Sources/Fast/SyncCenter.swift#L2055-L2061)

### ego lite

**Inferred from published docs.** The native reference selects a numeric task-space ID inside a CLI invocation. The task space uses the profile chosen at creation. Hand-off transfers control to the user and blocks such calls as tab listing, snapshot and raw CDP. Take-over returns control to the agent, and completion leaves a user-owned Space open. The vendor documents parallel work and lets the user watch or take over a Space while other Spaces run. The API contract and product description are the available evidence for focus and enforcement. [`native-bindings-api.md:16-61`](https://github.com/citrolabs/ego-lite/blob/1d6c2e61c99f445f97c5ab1e91b47ee86f207ff9/docs/native-bindings-api.md#L16-L61) [`native-bindings-api.md:470-496`](https://github.com/citrolabs/ego-lite/blob/1d6c2e61c99f445f97c5ab1e91b47ee86f207ff9/docs/native-bindings-api.md#L470-L496) [`native-bindings-api.md:601-651`](https://github.com/citrolabs/ego-lite/blob/1d6c2e61c99f445f97c5ab1e91b47ee86f207ff9/docs/native-bindings-api.md#L601-L651) [`native-bindings-api.md:701-709`](https://github.com/citrolabs/ego-lite/blob/1d6c2e61c99f445f97c5ab1e91b47ee86f207ff9/docs/native-bindings-api.md#L701-L709) [Space](https://lite.ego.app/document/en/docs/space). [Run tasks with multiple Profiles](https://lite.ego.app/document/en/docs/multiple-profiles).

Background tab creation, overlapping agent work and user takeover already have precedents. Ararat proposes to preserve the user's selection throughout agent work, keep each task in one Arc-style space and profile, enforce temporary control at the task's CDP entry point, and expose take-over and hand-back in the sidebar. Exact focus behaviour under load and the full combination in a shipping browser remain unverified.

The following commits and root licence files identify the sources read.

- Arx [`c00f4c1fb485ebc434624be1656b004408ca7752`](https://github.com/CaptureContext/arx-browser/tree/c00f4c1fb485ebc434624be1656b004408ca7752) ([GPL-3.0](https://github.com/CaptureContext/arx-browser/blob/c00f4c1fb485ebc434624be1656b004408ca7752/LICENSE)).
- Flecha [`368d778a9629413e2dbf07377b06c57ff2006a39`](https://github.com/lucianodiisouza/flecha-browser/tree/368d778a9629413e2dbf07377b06c57ff2006a39) ([MIT](https://github.com/lucianodiisouza/flecha-browser/blob/368d778a9629413e2dbf07377b06c57ff2006a39/LICENSE)).
- BrowserOS [`86d302c2e29ab92c55bcf65012d4d8193465b41d`](https://github.com/browseros-ai/BrowserOS/tree/86d302c2e29ab92c55bcf65012d4d8193465b41d) ([AGPL-3.0](https://github.com/browseros-ai/BrowserOS/blob/86d302c2e29ab92c55bcf65012d4d8193465b41d/LICENSE)).
- Yab [`4453fc9ef3b91d786efefb59c189e1e6661578c1`](https://github.com/yetanotherbrowser/yab/tree/4453fc9ef3b91d786efefb59c189e1e6661578c1) ([Apache-2.0](https://github.com/yetanotherbrowser/yab/blob/4453fc9ef3b91d786efefb59c189e1e6661578c1/LICENSE)).
- ego lite [`1d6c2e61c99f445f97c5ab1e91b47ee86f207ff9`](https://github.com/citrolabs/ego-lite/tree/1d6c2e61c99f445f97c5ab1e91b47ee86f207ff9) ([MIT](https://github.com/citrolabs/ego-lite/blob/1d6c2e61c99f445f97c5ab1e91b47ee86f207ff9/LICENSE) for the public repository).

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
- The source survey in §8 used static reading. Product builds and live behaviour were unverified.
- Patents were not checked.

## Sources

- ego lite: https://github.com/citrolabs/ego-lite (at `1d6c2e61c99f445f97c5ab1e91b47ee86f207ff9`: README, `docs/native-bindings-api.md`, `package/ego-browser/skill-body/SKILL.md`, `skills/ego-browser/references/clearing-state.md`, `docs/local-runtime-development.md`), https://lite.ego.app/document/en/docs/space, https://lite.ego.app/document/en/docs/product-introduce, https://lite.ego.app/document/en/docs/multiple-profiles, https://lite.ego.app/document/en/docs/snapshot, https://lite.ego.app/document/en/docs/claude-code, https://lite.ego.app/document/en/docs/custom-agent-harness, https://lite.ego.app/terms, https://lite.ego.app/privacy, https://lite.ego.app/changelog
- Arc's end: https://techcrunch.com/2026/10/22/arc-browser-sunsets-december-22-as-the-browser-company-doubles-down-on-dia/, https://byearc.com/browsers/arc
- Claude in Chrome: https://support.claude.com/en/articles/12012173-get-started-with-claude-in-chrome
- Arc successors: https://byearc.com/, https://arxbrowser.net/, https://github.com/CaptureContext/arx-browser, https://github.com/browseros-ai/BrowserOS, https://flecha.dev/, https://github.com/lucianodiisouza/flecha-browser, https://tangent.place/, https://journey.pulse-it.kr/
- Chrome DevTools MCP: https://developer.chrome.com/blog/chrome-devtools-mcp-debug-your-browser-session
