# Interaction checks

A repeatable browser check for the journeys static rendering cannot cover:
keyboard focus, overlapping responses, scan races, preview/apply/undo, stale
plan refusal and recovery, redaction, and empty/unreadable states.

This guide adds no app dependency and changes no production code. It uses the
built Vite preview, an external Playwright installation, an in-memory clone of
`ui/src/snapshot.fixture.json`, and synthetic `/api/*` responses. It never
starts `atb serve`, never reads a developer profile, and never installs skills.
The tracked seed `ui/src/snapshot.fixture.json` stays untouched.

## Environment used on 2026-12-18

| Item | Version / result |
|---|---|
| Repository | branch `advisor/110-interaction-coverage`, starting commit `cafac02` |
| OS | Linux 7.3.0-15-generic x86_64 |
| Node / npm | v26.15.0 / 12.2.3 (host has no Node 22.12 from `.nvmrc`; this Node satisfies the package engine) |
| Vite | 8.4.2 |
| Playwright | 1.61.1 |
| Chromium | 149.0.7827.55, headless |
| Fixture | `ui/src/snapshot.fixture.json`, unchanged |

## Replay recipe

Run the server and the client in separate terminals. Set `REPO` to the absolute
checkout path before leaving it.

### 1. Build and prove the fixture stays untouched

```sh
REPO=/absolute/path/to/agent-toolbox
cd "$REPO"
npm --prefix ui run build
git diff --exit-code -- ui/src/snapshot.fixture.json
```

The build must pass and the diff command must exit `0`.

### 2. Prepare a disposable runner outside the checkout

The runner is not part of the app dependencies. Playwright is installed only in
its own directory.

```sh
rm -rf /tmp/atb-interaction-runner
mkdir -p /tmp/atb-interaction-runner
cd /tmp/atb-interaction-runner
npm init -y
npm install playwright@1.61.1
npx playwright install chromium
```

Save the script in [the script section](#interaction-checksmjs) as
`/tmp/atb-interaction-runner/interaction-checks.mjs`. A compatible newer
Playwright build is also acceptable, but record the versions it actually used.

### 3. Start the preview in a separate terminal

```sh
REPO=/absolute/path/to/agent-toolbox
cd "$REPO"
npm --prefix ui run preview -- --host 127.0.0.1 --port 4173 --strictPort
```

Wait for `http://127.0.0.1:4173/` to answer. Do not start `atb serve`. Stop the
preview with `Ctrl+C` when the run is complete.

### 4. Run the checks

```sh
REPO=/absolute/path/to/agent-toolbox
cd /tmp/atb-interaction-runner
node interaction-checks.mjs "$REPO"
```

The script exits `0` only when every mandatory case passes at both viewports,
no unexpected request was made, no page error occurred, and the synthetic
secret canary did not reach the browser console.

## What is intercepted

Routes are registered on the browser context before the first navigation.

| Request | Response |
|---|---|
| Non-preview origin | Aborted and recorded as an unexpected request. |
| `./snapshot.json` | Denied with `404` and recorded as an unexpected fallback. |
| Unknown `/api/*` route or wrong query | Denied with `404` and recorded as unexpected. |
| `GET /api/config` | Stubbed with an `AppConfig` shape; the empty-snapshot journey opens Usage and reads it. |
| `GET /api/snapshot` and `GET /api/snapshot?fresh=1` | Synthetic snapshot or deliberate race response. |
| `POST /api/mcp/plan` | Stable incrementing plan id, diff shaped against `api.ts` and `types.ts`. |
| `POST /api/mcp/apply` | Applies the toggle, or returns `409` stale refusal; returns `Applied`. |
| `POST /api/journal` | Empty before apply, one entry after apply, empty after undo. |
| `POST /api/undo` | Returns `1` and restores the initial snapshot for the matching id. |

The in-memory snapshot keeps the read-only `contract-server` row as the
negative control. It adds `interactive-server`: enabled, `writable: true`,
`read_only: false`, no app owner, an existing agent id, a
source file with line and absolute path, and matching counters. It also adds an
active finding that targets that server, so finding-to-source is exercised, and
uses only the core's `⟨redacted⟩` marker in the synthetic server fields.

## Cases

The same cases run at `390x844` and `1280x800`:

1. **negative-control** — the writable row shows toggle and delete controls;
   the immutable row shows neither and opens no plan or diff sheet.
2. **cancel** — a preview is requested; Cancel sends zero apply requests.
3. **apply-and-undo** — a first preview is cancelled with zero applies; a
   second preview applies once, updates the visible row, creates one journal
   entry, and history Undo sends that same id once and restores the initial
   snapshot.
4. **stale-apply-retry** — Apply is refused with a stale message, the diff sheet
   stays open and the snapshot is unchanged; Cancel closes it, a new preview
   gets a new id, and retry succeeds.
5. **finding-to-source** — a finding opens its inspector, then View details
   opens the MCP server and shows its source file.
6. **keyboard-focus-return** — the palette and the diff sheet take focus when
   opened by keyboard; Escape closes each and returns focus to its opener.
7. **redacted-content** — both redaction chips render, the redacted marker is
   shown, no reveal control exists, and the canary is absent.
8. **empty-unreadable** — the ignored `config_unreadable` finding keeps its
   stamp, severity, evidence path and remediation; an empty snapshot shows the
   Findings and MCP empty states, and Usage reads its stubbed endpoint config.
9. **scan-race** — a delayed fresh scan is answered after a newer scan; the
   newer host remains on screen and the older response is discarded.

## Results on 2026-12-18

Both viewport runs printed `10/10 passed, 0 hygiene issue(s)` and exited `0`,
covering all nine mandatory cases plus request/log hygiene.

| Route | 390x844 | 1280x800 |
|---|---:|---:|
| `GET /api/config` | 1 | 1 |
| `GET /api/snapshot` | 13 | 13 |
| `GET /api/snapshot?fresh=1` | 2 | 2 |
| `POST /api/mcp/plan` | 6 | 6 |
| `POST /api/mcp/apply` | 3 | 3 |
| `POST /api/journal` | 2 | 2 |
| `POST /api/undo` | 1 | 1 |
| Static snapshot fallback denials | 0 | 0 |

Focus restoration passed at both viewports: no missing focus restoration was
observed.

### Verification gates

| Command | Result |
|---|---|
| `git diff --check` | Exit `0` |
| `npm ci && npm --prefix ui ci` | Exit `0` (0 vulnerabilities; 2 root packages and 182 UI packages installed) |
| `npm --prefix ui run lint` | Exit `0` |
| `npm --prefix ui test` | 29 test files, 181 tests passed |
| `npm --prefix ui run build` | Exit `0` |
| `npm --prefix ui run build && git diff --exit-code -- ui/src/snapshot.fixture.json` | Exit `0`; the fixture was unchanged |
| `node interaction-checks.mjs "$REPO"` | Exit `0`; 10/10 passed at both viewports |

## Observed defects

These are recorded by this run, not fixed by this plan.

- **390x844 — initial inspector covers the rail and has no pointer close
  button.** The fixed `336px` inspector overlaps the rail at narrow widths. The
  no-selection Scan provenance panel has no close control, so a pointer-only
  user cannot dismiss it to reach rail navigation. Keyboard `Ctrl+I` closes it.
  After closing it, selecting a row or port changes the selection but does not
  reopen the inspector; the runner uses `Ctrl+I` again to show the selected
  panel.
- **390x844 — MCP matrix sticky name column covers the port buttons.** The
  table's first column is wider than the narrow canvas and stays sticky, so
  pointer clicks on port cells are intercepted by `th.name`. The runner focuses
  the port and presses `Enter`.
- **390x844 — toast overlaps underlying controls.** The fixed toast intercepted
  a rail navigation click after Apply and the diff sheet's Cancel button after a
  stale refusal. The runner dismisses the toast before clicking those controls.
  This was not observed at `1280x800`.

## Skipped races and unavailable checks

- **Initial-load scan race: trigger blocked.** The first-run chrome renders no
  command palette and disables both Retry and Rescan while `scanning` is true.
  A second scan cannot be started from the UI during the first load, so that
  race cannot be triggered here. The reachable race — a Rescan started while a
  fresh scan is still pending via the command palette — is the **scan-race**
  case above.
- No other mandatory case was skipped. The clean-install gate passed as recorded
  under Verification gates. If the network is unavailable on a rerun, record it
  as unavailable rather than replacing it with a partial install.

## `interaction-checks.mjs`

```js
// Plan 110 interaction checks. Run from a disposable runner with Playwright:
//   node interaction-checks.mjs /absolute/path/to/agent-toolbox
// The built Vite preview must already listen on http://127.0.0.1:4173.
import { chromium } from "playwright";
import { readFileSync } from "node:fs";
import path from "node:path";

const REPO = process.argv[2];
if (!REPO) {
  console.error("usage: node interaction-checks.mjs <repo-root>");
  process.exit(2);
}

const PREVIEW = "http://127.0.0.1:4173";
const FIXTURE = JSON.parse(
  readFileSync(path.join(REPO, "ui/src/snapshot.fixture.json"), "utf8"),
);
const SECRET_CANARY = "atb-110-secret-canary-never-render";
const INTERACTIVE_FILE = "~/.contract/interactive.json";
const INTERACTIVE_PATH = "/home/contract/.contract/interactive.json";
const INTERACTIVE_SNIPPET = `{
  "interactive-server": {
    "command": "interactive-runner",
    "args": ["--safe"],
    "env": { "INTERACTIVE_TOKEN": "⟨redacted⟩", "MODE": "safe" },
    "headers": { "Authorization": "⟨redacted⟩" }
  }
}`;

const MANDATORY = [
  "negative-control",
  "cancel",
  "apply-and-undo",
  "stale-apply-retry",
  "finding-to-source",
  "keyboard-focus-return",
  "redacted-content",
  "empty-unreadable",
  "scan-race",
];

function check(condition, message) {
  if (!condition) throw new Error(message);
}

function makeSnapshot(mode = "normal") {
  const snapshot = structuredClone(FIXTURE);
  const agent = snapshot.agents.find((entry) => entry.id === "contract-agent");

  snapshot.mcp.push({
    name: "interactive-server",
    agent: "contract-agent",
    shared: false,
    transport: "stdio",
    command: "interactive-runner",
    args: ["--safe"],
    env: { INTERACTIVE_TOKEN: "⟨redacted⟩", MODE: "safe" },
    headers: { Authorization: "⟨redacted⟩" },
    enabled: true,
    source: { file: INTERACTIVE_FILE, line: 2, path: INTERACTIVE_PATH },
    redacted: ["INTERACTIVE_TOKEN", "Authorization"],
    read_only: false,
    writable: true,
    snippet: INTERACTIVE_SNIPPET,
    normalised: { json: INTERACTIVE_SNIPPET },
  });
  snapshot.counters.mcp_servers += 1;
  snapshot.counters.mcp_declarations += 1;
  if (agent) agent.mcp_servers = (agent.mcp_servers ?? 0) + 1;

  snapshot.findings.push({
    id: "F-110active",
    ignored: false,
    severity: "attention",
    kind: "mcp_divergent",
    category: "mcp",
    also_in: [],
    agents: ["contract-agent"],
    title: "Interactive server definition differs",
    detail: "The interactive server declares a different command in another agent.",
    evidence: { file: INTERACTIVE_FILE, line: 2, path: INTERACTIVE_PATH },
    target: {
      kind: "mcp_server",
      agent: "contract-agent",
      name: "interactive-server",
      file: INTERACTIVE_FILE,
    },
    remediation: "Run atb mcp --disable interactive-server --agent contract-agent --apply",
  });
  // The fixture's original finding is ignored. Keep the active counters honest:
  // one active attention finding and one ignored broken finding.
  snapshot.counters.findings = 1;
  snapshot.counters.ignored = 1;
  snapshot.counters.broken = 0;
  snapshot.counters.credentials = 0;
  snapshot.counters.attention = 1;
  snapshot.counters.notes = 0;

  if (mode === "empty") {
    snapshot.mcp = [];
    snapshot.findings = [];
    snapshot.ignored_findings = [];
    snapshot.counters.mcp_servers = 0;
    snapshot.counters.mcp_declarations = 0;
    snapshot.counters.findings = 0;
    snapshot.counters.ignored = 0;
    snapshot.counters.broken = 0;
    snapshot.counters.credentials = 0;
    snapshot.counters.attention = 0;
    snapshot.counters.notes = 0;
    for (const entry of snapshot.agents) {
      entry.mcp_servers = 0;
      entry.mcp_shared = 0;
    }
  }
  return snapshot;
}

function createState() {
  const initialSnapshot = makeSnapshot("normal");
  return {
    initialSnapshot,
    emptySnapshot: makeSnapshot("empty"),
    snapshot: structuredClone(initialSnapshot),
    mode: "normal",
    journal: [],
    planSeq: 0,
    currentPlan: null,
    applied: null,
    refuseNextApply: false,
    race: null,
    freshHosts: [],
    requests: [],
    unexpected: [],
    staticFallbackCount: 0,
    planPayloads: [],
    applyPayloads: [],
    undoPayloads: [],
  };
}

async function json(route, status, payload) {
  await route.fulfill({
    status,
    contentType: "application/json",
    body: JSON.stringify(payload),
  });
}

function recordUnexpected(state, message) {
  state.unexpected.push(message);
}

function countRequests(state, since, method, pathName, search) {
  return state.requests
    .slice(since)
    .filter(
      (entry) =>
        entry.method === method &&
        entry.path === pathName &&
        (search === undefined || entry.search === search),
    ).length;
}

function makeRace() {
  return {
    firstArrived: false,
    firstSeenResolve: null,
    releaseFirst: null,
    firstCompleted: false,
  };
}

async function api(route, request, url, body, state) {
  const method = request.method();
  const pathName = url.pathname;

  if (pathName === "/api/snapshot" && method === "GET") {
    if (url.search !== "" && url.search !== "?fresh=1") {
      recordUnexpected(state, `unknown snapshot query ${url.search}`);
      return json(route, 404, { error: "unknown snapshot query" });
    }
    const fresh = url.search === "?fresh=1";
    if (state.race && fresh) {
      const race = state.race;
      if (!race.firstArrived) {
        race.firstArrived = true;
        await new Promise((resolve) => {
          race.releaseFirst = resolve;
          race.firstSeenResolve?.();
        });
        const older = structuredClone(state.snapshot);
        older.host = "older-host";
        state.freshHosts.push(older.host);
        await json(route, 200, older);
        race.firstCompleted = true;
        return;
      }
      const newer = structuredClone(state.snapshot);
      newer.host = "newer-host";
      state.freshHosts.push(newer.host);
      return json(route, 200, newer);
    }
    const snapshot =
      state.mode === "empty" ? state.emptySnapshot : state.snapshot;
    return json(route, 200, structuredClone(snapshot));
  }

  if (pathName === "/api/config" && method === "GET") {
    return json(route, 200, {
      agentsview_url: null,
      agentsview_token_set: false,
      default_url: "http://127.0.0.1:8080",
      config_file: "~/.config/agent-toolbox/config.toml",
      token_file: "~/.config/agent-toolbox/token",
    });
  }

  if (pathName === "/api/mcp/plan" && method === "POST") {
    state.planPayloads.push(body);
    const enabling = body?.enabled === true;
    const plan = {
      id: `plan-${++state.planSeq}`,
      target: INTERACTIVE_PATH,
      op: enabling ? "mcp.enable" : "mcp.disable",
      diff: [
        { kind: "context", text: "{", old_line: 1, new_line: 1 },
        { kind: "context", text: '  "interactive-server": {', old_line: 2, new_line: 2 },
        {
          kind: "remove",
          text: enabling ? '    "enabled": false' : '    "enabled": true',
          old_line: 3,
        },
        {
          kind: "add",
          text: enabling ? '    "enabled": true' : '    "enabled": false',
          new_line: 3,
        },
        { kind: "context", text: "  }", old_line: 4, new_line: 4 },
        { kind: "context", text: "}", old_line: 5, new_line: 5 },
      ],
      redactions: 0,
    };
    state.currentPlan = plan;
    return json(route, 200, plan);
  }

  if (pathName === "/api/mcp/apply" && method === "POST") {
    state.applyPayloads.push(body);
    if (state.refuseNextApply) {
      state.refuseNextApply = false;
      return json(route, 409, {
        error: "stale preview: the file changed after this plan was made",
      });
    }
    if (!state.currentPlan || state.currentPlan.id !== body?.id) {
      return json(route, 409, {
        error: "stale plan: preview again before applying",
      });
    }
    const plan = state.currentPlan;
    const row = state.snapshot.mcp.find(
      (entry) =>
        entry.name === "interactive-server" &&
        entry.agent === "contract-agent" &&
        entry.source.file === INTERACTIVE_FILE,
    );
    if (!row) return json(route, 409, { error: "target is no longer in the scan" });
    row.enabled = plan.op === "mcp.enable";
    const applied = {
      applied: true,
      id: plan.id,
      target: plan.target,
      backup: "/home/contract/.agent-toolbox/backups/interactive.json-110.bak",
    };
    state.applied = applied;
    state.journal = [
      {
        id: plan.id,
        at: String(Math.floor(Date.now() / 1000)),
        target: plan.target,
        backup: applied.backup,
        op: plan.op,
        kind: "text",
        state: "done",
      },
    ];
    state.currentPlan = null;
    return json(route, 200, applied);
  }

  if (pathName === "/api/journal" && method === "POST") {
    return json(route, 200, state.journal);
  }

  if (pathName === "/api/undo" && method === "POST") {
    state.undoPayloads.push(body);
    if (state.applied && state.applied.id === body?.id) {
      state.snapshot = structuredClone(state.initialSnapshot);
      state.journal = [];
      state.applied = null;
      state.currentPlan = null;
      return json(route, 200, 1);
    }
    return json(route, 200, 0);
  }

  recordUnexpected(state, `unknown API request ${method} ${pathName}${url.search}`);
  return json(route, 404, { error: "unknown API request" });
}

async function attachRoutes(context, state) {
  await context.route("**/*", async (route) => {
    const request = route.request();
    const url = new URL(request.url());
    let body;
    try {
      body = request.postData() ? JSON.parse(request.postData()) : undefined;
    } catch {
      body = undefined;
    }
    state.requests.push({
      method: request.method(),
      path: url.pathname,
      search: url.search,
      body,
    });

    if (url.origin !== PREVIEW) {
      recordUnexpected(state, `non-preview origin ${request.url()}`);
      await route.abort();
      return;
    }

    if (url.pathname === "/snapshot.json") {
      state.staticFallbackCount += 1;
      recordUnexpected(state, "static snapshot fallback was requested");
      await route.fulfill({
        status: 404,
        contentType: "text/plain",
        body: "static snapshot fallback is denied",
      });
      return;
    }

    if (url.pathname.startsWith("/api/")) {
      await api(route, request, url, body, state);
      return;
    }

    await route.continue();
  });
}

async function loadApp(page, state, mode = "normal") {
  state.mode = mode;
  state.snapshot = structuredClone(
    mode === "empty" ? state.emptySnapshot : state.initialSnapshot,
  );
  state.journal = [];
  state.currentPlan = null;
  state.applied = null;
  state.refuseNextApply = false;
  state.race = null;
  await page.goto(PREVIEW, { waitUntil: "domcontentloaded" });
  await page.getByRole("heading", { name: "Overview", exact: true }).waitFor();
}

async function ensureInspectorClosed(page) {
  // At 390px the inspector is a fixed overlay over the rail. The initial
  // provenance panel has no pointer close control, so the keyboard shortcut is
  // the reliable way to close the panel before a rail click.
  const className = await page.locator(".app").getAttribute("class");
  if (className && !className.split(/\s+/).includes("inspector-closed")) {
    await page.keyboard.press("Control+i");
    await page.waitForTimeout(30);
  }
}

async function openInspectorIfClosed(page) {
  const className = await page.locator(".app").getAttribute("class");
  if (className && className.split(/\s+/).includes("inspector-closed")) {
    await page.keyboard.press("Control+i");
    await page.waitForTimeout(30);
  }
}

async function dismissToast(page) {
  const toast = page.locator(".toast");
  if ((await toast.count()) === 0) return;
  const dismiss = toast.getByRole("button", { name: "Dismiss", exact: true });
  if ((await dismiss.count()) > 0) await dismiss.click();
  await toast.waitFor({ state: "detached" });
}

async function openView(page, label) {
  await ensureInspectorClosed(page);
  await page
    .locator("aside.rail nav.rail-nav button")
    .filter({ hasText: label })
    .first()
    .click();
  await page.getByRole("heading", { name: label, exact: true }).waitFor();
}

async function selectPort(page, name) {
  const port = page.locator(
    `.port[data-name="${name}"][data-agent="contract-agent"]`,
  );
  // Keyboard activation avoids the 390px matrix's sticky name column, which
  // covers pointer clicks on the port cells.
  await port.focus();
  await page.keyboard.press("Enter");
  await openInspectorIfClosed(page);
  const title = page.locator("aside.inspector .inspector-head .title");
  await title.filter({ hasText: name }).waitFor();
  return title;
}

async function openPlanFromInspector(page) {
  const button = page
    .locator("aside.inspector .actions button.btn")
    .filter({ hasText: "Disable…" })
    .first();
  await button.click();
  const dialog = page.getByRole("dialog", { name: "Diff", exact: true });
  await dialog.waitFor();
  return dialog;
}

async function runCase(results, name, fn) {
  try {
    await fn();
    results.push({ name, status: "PASS" });
    console.log(`  PASS ${name}`);
  } catch (error) {
    results.push({ name, status: "FAIL", error: String(error?.message ?? error) });
    console.log(`  FAIL ${name}: ${error?.message ?? error}`);
  }
}

async function runViewport(browser, viewport) {
  console.log(
    `\nViewport ${viewport.width}x${viewport.height}`,
  );
  const context = await browser.newContext({ viewport, deviceScaleFactor: 1 });
  const state = createState();
  const pageErrors = [];
  const consoleMessages = [];
  const page = await context.newPage();
  page.setDefaultTimeout(8000);
  page.on("pageerror", (error) => pageErrors.push(String(error)));
  page.on("console", (message) => consoleMessages.push(message.text()));
  await attachRoutes(context, state);

  const results = [];

  await runCase(results, "negative-control", async () => {
    await loadApp(page, state);
    await openView(page, "Agents");
    const agentRow = page
      .locator("table.data tbody tr")
      .filter({ hasText: "Contract Agent" })
      .first();
    await agentRow.focus();
    await page.keyboard.press("Enter");
    await openInspectorIfClosed(page);
    const inspector = page.locator("aside.inspector");
    await inspector.waitFor();
    const writableRow = inspector
      .locator(".inspectrow")
      .filter({ hasText: "interactive-server" })
      .first();
    const immutableRow = inspector
      .locator(".inspectrow")
      .filter({ hasText: "contract-server" })
      .first();
    await writableRow.waitFor();
    await immutableRow.waitFor();
    check(
      (await writableRow.locator(".copybtn").count()) === 2,
      "writable row must show toggle and delete controls",
    );
    check(
      (await immutableRow.locator(".copybtn").count()) === 0,
      "immutable row must not show toggle or delete controls",
    );

    await openView(page, "MCP");
    const immutablePort = page.locator(
      '.port[data-name="contract-server"][data-agent="contract-agent"]',
    );
    const before = state.requests.length;
    await immutablePort.focus();
    await page.keyboard.press("Enter");
    await page.waitForTimeout(80);
    check(
      countRequests(state, before, "POST", "/api/mcp/plan") === 0,
      "activating an immutable port must not request a plan",
    );
    check(
      (await page.locator(".diffsheet").count()) === 0,
      "an immutable row must not open a diff sheet",
    );
  });

  await runCase(results, "cancel", async () => {
    await loadApp(page, state);
    await openView(page, "MCP");
    await selectPort(page, "interactive-server");
    const beforePlan = state.requests.length;
    const dialog = await openPlanFromInspector(page);
    check(
      countRequests(state, beforePlan, "POST", "/api/mcp/plan") === 1,
      "opening preview must send one plan request",
    );
    await dialog.getByRole("button", { name: "Cancel", exact: true }).click();
    await page
      .getByRole("dialog", { name: "Diff", exact: true })
      .waitFor({ state: "detached" });
    check(
      countRequests(state, beforePlan, "POST", "/api/mcp/apply") === 0,
      "cancel must produce zero apply requests",
    );
  });

  await runCase(results, "apply-and-undo", async () => {
    await loadApp(page, state);
    await openView(page, "MCP");
    await selectPort(page, "interactive-server");
    const before = state.requests.length;
    let dialog = await openPlanFromInspector(page);
    await dialog.getByRole("button", { name: "Cancel", exact: true }).click();
    await dialog.waitFor({ state: "detached" });
    check(
      countRequests(state, before, "POST", "/api/mcp/apply") === 0,
      "cancelled first preview must produce zero apply requests",
    );

    dialog = await openPlanFromInspector(page);
    await dialog.getByRole("button", { name: "Apply diff", exact: true }).click();
    await page
      .getByRole("status")
      .filter({ hasText: "Applied mcp.disable" })
      .waitFor();
    check(
      countRequests(state, before, "POST", "/api/mcp/apply") === 1,
      "second preview must produce exactly one apply request",
    );
    check(
      countRequests(state, before, "POST", "/api/mcp/plan") === 2,
      "cancel then apply flow must need two plan requests",
    );
    const appliedId = state.applied?.id;
    check(Boolean(appliedId), "apply must produce a plan id");
    const inspector = page.locator("aside.inspector");
    await inspector.getByRole("button", { name: "Enable…", exact: true }).waitFor();
    check(
      (await inspector.innerText()).includes("Disabled"),
      "applied snapshot must show the server disabled",
    );
    await dismissToast(page);

    await openView(page, "Findings");
    await page
      .getByRole("button", { name: "Recent edits", exact: true })
      .click();
    const history = page.getByRole("dialog", { name: "Recent edits", exact: true });
    await history.waitFor();
    await history.getByText("mcp.disable").waitFor();
    const beforeUndo = state.requests.length;
    await history.getByRole("button", { name: "Undo", exact: true }).first().click();
    await page
      .getByRole("status")
      .filter({ hasText: "Undone (mcp.disable)" })
      .waitFor();
    await history.getByText("No edits yet.").waitFor();
    check(
      countRequests(state, beforeUndo, "POST", "/api/undo") === 1,
      "history undo must send one undo request",
    );
    check(
      state.undoPayloads.at(-1)?.id === appliedId,
      "undo request must send the applied plan id",
    );
    check(state.snapshot.mcp.find((entry) => entry.name === "interactive-server")?.enabled === true, "undo must restore the initial snapshot");
    await dismissToast(page);
    await history.getByRole("button", { name: "Close", exact: true }).click();
    await history.waitFor({ state: "detached" });
  });

  await runCase(results, "stale-apply-retry", async () => {
    await loadApp(page, state);
    await openView(page, "MCP");
    await selectPort(page, "interactive-server");
    const before = state.requests.length;
    let dialog = await openPlanFromInspector(page);
    const stalePlanId = state.currentPlan?.id;
    check(Boolean(stalePlanId), "first preview must create a plan");
    state.refuseNextApply = true;
    await dialog.getByRole("button", { name: "Apply diff", exact: true }).click();
    await page
      .getByRole("alert")
      .filter({ hasText: "stale preview" })
      .waitFor();
    check(
      countRequests(state, before, "POST", "/api/mcp/apply") === 1,
      "stale refusal must use one apply request",
    );
    check(
      (await page.locator(".diffsheet").count()) === 1,
      "stale refusal must keep the diff sheet open",
    );
    check(
      state.snapshot.mcp.find((entry) => entry.name === "interactive-server")?.enabled === true,
      "stale refusal must not change the snapshot",
    );
    await dismissToast(page);
    await dialog.getByRole("button", { name: "Cancel", exact: true }).click();
    await dialog.waitFor({ state: "detached" });

    dialog = await openPlanFromInspector(page);
    const retryPlanId = state.currentPlan?.id;
    check(
      retryPlanId && retryPlanId !== stalePlanId,
      "new preview after refusal must create a new plan id",
    );
    await dialog.getByRole("button", { name: "Apply diff", exact: true }).click();
    await page
      .getByRole("status")
      .filter({ hasText: "Applied mcp.disable" })
      .waitFor();
    check(
      countRequests(state, before, "POST", "/api/mcp/apply") === 2,
      "refusal plus retry must send two apply requests",
    );
    check(
      state.snapshot.mcp.find((entry) => entry.name === "interactive-server")?.enabled === false,
      "retry after refusal must apply the change",
    );
  });

  await runCase(results, "finding-to-source", async () => {
    await loadApp(page, state);
    await openView(page, "Findings");
    const row = page
      .locator(".finding")
      .filter({ hasText: "Interactive server definition differs" })
      .first();
    await row.waitFor();
    await row.focus();
    await page.keyboard.press("Enter");
    await openInspectorIfClosed(page);
    const inspector = page.locator("aside.inspector");
    await inspector
      .locator(".inspector-head .title")
      .filter({ hasText: "Interactive server definition differs" })
      .waitFor();
    await inspector
      .getByRole("button", { name: "View details", exact: true })
      .click();
    await page.getByRole("heading", { name: "MCP", exact: true }).waitFor();
    await inspector
      .locator(".inspector-head .title")
      .filter({ hasText: "interactive-server" })
      .waitFor();
    check(
      (await inspector.innerText()).includes(INTERACTIVE_FILE),
      "finding source must show the server source file",
    );
  });

  await runCase(results, "keyboard-focus-return", async () => {
    await loadApp(page, state);
    const search = page.locator(".topstrip .searchbox");
    await search.focus();
    await page.keyboard.press("Enter");
    await page.locator(".palette").waitFor();
    check(
      await page.evaluate(() => document.activeElement?.closest(".palette") !== null),
      "palette must take focus when opened by keyboard",
    );
    await page.keyboard.press("Escape");
    await page.locator(".palette").waitFor({ state: "detached" });
    check(
      await search.evaluate((element) => element === document.activeElement),
      "closing the palette must return focus to its opener",
    );

    await openView(page, "MCP");
    await selectPort(page, "interactive-server");
    const opener = page
      .locator("aside.inspector .actions button.btn")
      .filter({ hasText: "Disable…" })
      .first();
    await opener.focus();
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog", { name: "Diff", exact: true });
    await dialog.waitFor();
    check(
      await page.evaluate(() => document.activeElement?.closest(".diffsheet") !== null),
      "diff sheet must take focus when opened by keyboard",
    );
    await page.keyboard.press("Escape");
    await dialog.waitFor({ state: "detached" });
    check(
      await opener.evaluate((element) => element === document.activeElement),
      "closing the diff sheet must return focus to its opener",
    );
  });

  await runCase(results, "redacted-content", async () => {
    await loadApp(page, state);
    await openView(page, "MCP");
    await selectPort(page, "interactive-server");
    const inspector = page.locator("aside.inspector");
    await inspector
      .locator('.redaction[aria-label="INTERACTIVE_TOKEN: redacted value"]')
      .waitFor();
    await inspector
      .locator('.redaction[aria-label="Authorization: redacted value"]')
      .waitFor();
    const text = await inspector.innerText();
    check(text.includes("⟨redacted⟩"), "redacted marker must render in the inspector");
    check(!text.includes(SECRET_CANARY), "secret canary must not appear in the inspector");
    check(
      (await inspector.getByRole("button", { name: /reveal/i }).count()) === 0,
      "redacted values must not expose a reveal control",
    );
  });

  await runCase(results, "empty-unreadable", async () => {
    await loadApp(page, state, "normal");
    await openView(page, "Findings");
    await page
      .locator(".finding-filter")
      .getByRole("button", { name: "Ignored", exact: true })
      .click();
    const ignoredRow = page
      .locator(".finding")
      .filter({ hasText: "Contract finding" })
      .first();
    await ignoredRow.waitFor();
    check(
      (await ignoredRow.innerText()).includes("IGNORED"),
      "unreadable finding must keep its ignored stamp",
    );
    await ignoredRow.focus();
    await page.keyboard.press("Enter");
    await openInspectorIfClosed(page);
    const inspector = page.locator("aside.inspector");
    const details = await inspector.innerText();
    check(details.includes("Broken"), "unreadable finding must show its concern");
    check(
      details.includes("~/.contract/mcp.json:1"),
      "unreadable finding must show its evidence path",
    );
    check(
      details.includes("Rewrite the file."),
      "unreadable finding must show its remediation",
    );

    await loadApp(page, state, "empty");
    await openView(page, "Findings");
    await page
      .getByRole("heading", { name: "No findings", exact: true })
      .waitFor();
    await openView(page, "MCP");
    await page
      .getByRole("heading", { name: "No MCP servers are configured", exact: true })
      .waitFor();
    await openView(page, "Usage");
    await page.getByLabel("Agents View endpoint", { exact: true }).waitFor();
  });

  await runCase(results, "scan-race", async () => {
    await loadApp(page, state);
    state.race = makeRace();
    const firstSeen = new Promise((resolve) => {
      state.race.firstSeenResolve = resolve;
    });
    await page.locator(".topstrip .btn.primary").click();
    await firstSeen;
    await page.locator(".scanbar").waitFor();
    await page.keyboard.press("Control+k");
    await page.locator(".palette").waitFor();
    await page.locator(".palette input").fill("Rescan");
    await page.keyboard.press("Enter");
    await page.locator(".rail-brand").filter({ hasText: "newer-host" }).waitFor();
    await page
      .locator(".topstrip .btn.primary:not([disabled])")
      .filter({ hasText: "Rescan" })
      .waitFor();
    state.race.releaseFirst();
    const deadline = Date.now() + 5000;
    while (!state.race.firstCompleted && Date.now() < deadline) {
      await page.waitForTimeout(10);
    }
    check(state.race.firstCompleted, "delayed first scan must complete");
    await page.waitForTimeout(120);
    const body = await page.locator("body").innerText();
    check(body.includes("newer-host"), "newer scan result must remain on screen");
    check(!body.includes("older-host"), "older delayed scan must be discarded");
    check(
      state.freshHosts.length >= 2 &&
        state.freshHosts[0] === "newer-host" &&
        state.freshHosts[1] === "older-host",
      "newer scan response must arrive before the delayed older response",
    );
  });

  // Close out mandatory cases and request hygiene for this viewport.
  const executed = new Set(results.filter((r) => r.status === "PASS").map((r) => r.name));
  for (const name of MANDATORY) {
    if (!executed.has(name)) {
      results.push({
        name,
        status: "FAIL",
        error: "mandatory case did not pass",
      });
      console.log(`  FAIL ${name}: mandatory case did not pass`);
    }
  }

  const unexpected = [...state.unexpected];
  if (pageErrors.length) unexpected.push(`page errors: ${pageErrors.join("; ")}`);
  const leaked = consoleMessages.filter((message) => message.includes(SECRET_CANARY));
  if (leaked.length) unexpected.push("secret canary appeared in browser console");
  if (unexpected.length) {
    console.log(`  FAIL request/log hygiene: ${unexpected.join(" | ")}`);
    results.push({
      name: "request-log-hygiene",
      status: "FAIL",
      error: unexpected.join(" | "),
    });
  } else {
    console.log("  PASS request-log-hygiene");
    results.push({ name: "request-log-hygiene", status: "PASS" });
  }

  const counts = new Map();
  for (const entry of state.requests) {
    if (!entry.path.startsWith("/api/") && entry.path !== "/snapshot.json") continue;
    const key = `${entry.method} ${entry.path}${entry.search === "?fresh=1" ? "?fresh=1" : ""}`;
    counts.set(key, (counts.get(key) ?? 0) + 1);
  }
  console.log("  Route counts:");
  for (const [key, total] of [...counts.entries()].sort()) {
    console.log(`    ${key}: ${total}`);
  }
  console.log(`  Static snapshot fallback denials: ${state.staticFallbackCount}`);

  await context.close();
  return {
    viewport,
    results,
    counts: Object.fromEntries([...counts.entries()].sort()),
    staticFallbackCount: state.staticFallbackCount,
    unexpected,
  };
}

const browser = await chromium.launch({ headless: true });
console.log(`Playwright Chromium ${browser.version()}`);
const runs = [];
try {
  for (const viewport of [
    { width: 390, height: 844 },
    { width: 1280, height: 800 },
  ]) {
    runs.push(await runViewport(browser, viewport));
  }
} finally {
  await browser.close();
}

console.log("\nSummary");
let failed = false;
for (const run of runs) {
  const failures = run.results.filter((entry) => entry.status !== "PASS");
  console.log(
    `  ${run.viewport.width}x${run.viewport.height}: ${
      run.results.length - failures.length
    }/${run.results.length} passed, ${run.unexpected.length} hygiene issue(s)`,
  );
  if (failures.length) failed = true;
}
if (failed) process.exit(1);
```
