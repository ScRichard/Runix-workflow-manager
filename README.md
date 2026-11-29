# Runix-workflow-manager

A lightweight local workflow automation tool with visual nodes, CRON scheduling, manual triggers, system commands, API calls, and Python execution.

> **Status:** early scaffold. This README documents the intended design and the conventions the code follows. It will be updated as milestones land. Nothing here claims a feature is implemented until the corresponding milestone is merged and tested.

---

## What it is

Runix-workflow-manager is a **native desktop application** (single Rust binary) for building and running small automation workflows on your own machine. You wire nodes together visually, trigger a flow manually or on a CRON schedule, and watch execution states update in the UI.

It is deliberately **not** a server, not multi-user, and not distributed. It is the simplest thing that does the job locally.

### Features (v1 scope)

- **Visual graph editor** — drag nodes, connect them, pan/zoom, powered by [`slint-node-editor`](https://github.com/tilladam/slint-node-editor).
- **Triggers** — manual button, or CRON schedule.
- **Node types** — manual trigger, CRON trigger, system command, HTTP request, Python script, delay, branch.
- **Live execution state** — nodes light up as they run, succeed, or fail.
- **JSON persistence** — each workflow is a human-readable `.json` file in `flows/`. Edit by hand or via the UI.
- **Reload without restart** — pick up edited flow files while the app is running.

### Explicit non-goals

These are out of scope by design, not by omission:

- No web server, no browser UI, no remote access.
- No database (SQLite or otherwise). JSON files are the store.
- No concurrent workflow execution. Runs are sequential.
- No background daemon. CRON fires only while the app is open.
- No embedded Python interpreter in v1 (see [Python execution](#python-execution)).

---

## Requirements

- **Rust** ≥ 1.95 (Slint requirement; `slint-node-editor` requires ≥ 1.92). Verified on `rustc 1.100.1`.
- **Python 3** on `PATH` — only if you use Python nodes.
- **Windows / macOS / Linux** — Slint supports all three; primary development target is Windows.

---

## Build and run

```sh
cargo build
cargo run
```

Lint and format:

```sh
cargo clippy -- -D warnings
cargo fmt
```

Run tests:

```sh
cargo test
```

---

## Project layout

```
runix-workflow-manager/
├── Cargo.toml
├── build.rs                 # compiles ui/app.slint via slint_build
├── AGENTS.md                # agent/contributor instructions
├── .agent/skills/           # project skills (workflow-node, slint-graph)
├── flows/                   # workflow JSON files (user-editable)
│   └── example.json
├── src/
│   ├── main.rs              # Slint window + scheduler loop
│   ├── model.rs             # Workflow, Node, Edge, NodeKind (serde)
│   ├── executor.rs          # sequential node runner
│   ├── scheduler.rs         # rcron tick loop
│   └── storage.rs           # JSON load/save
└── ui/
    └── app.slint            # NodeEditor component, node visuals
```

Single crate, single binary. No workspace.

---

## Workflow file format

Each workflow is one JSON file under `flows/`. The schema is owned by `src/model.rs`; this section documents it as a contract.

```json
{
  "id": "example",
  "name": "Example flow",
  "nodes": [
    {
      "id": "trigger",
      "kind": "ManualTrigger",
      "position": { "x": 40.0, "y": 80.0 },
      "config": {}
    },
    {
      "id": "hello",
      "kind": "Command",
      "position": { "x": 280.0, "y": 80.0 },
      "config": { "program": "echo", "args": ["hello"] }
    }
  ],
  "edges": [
    { "from": "trigger", "to": "hello" }
  ]
}
```

> The exact `config` shape per `NodeKind` is defined by the `NodeKind` enum in `src/model.rs`. This example is illustrative and will be kept in sync as node types are implemented — **do not** treat fields beyond `id`, `name`, `nodes`, `edges` as stable yet.

### Node kinds

| Kind | Purpose | Status |
|---|---|---|
| `ManualTrigger` | Entry point fired by a UI button | planned |
| `CronTrigger` | Entry point fired on a CRON schedule | planned |
| `Command` | Run a system command | planned |
| `Http` | Make an HTTP request | planned |
| `Python` | Run a Python script | planned |
| `Delay` | Wait for a duration | planned |
| `Branch` | Conditional routing | planned |

Status values are honest: "planned" means not yet implemented. They will change as milestones land.

---

## Python execution

Python nodes run `python -u <script>` (or `python -u -c <code>`) as a **subprocess**. Rationale:

- Keeps the binary free of `libpython` / PyO3 deployment complexity.
- `-u` forces unbuffered output, which is required to stream output back to the UI — Python block-buffers stdout when redirected.
- Isolates crashes and hangs from the host process.

Consequence: **Python 3 must be installed and on `PATH`.** If you need the full CPython ecosystem inside the process, that is a future decision requiring explicit approval (see `AGENTS.md` boundaries).

---

## CRON scheduling

CRON schedules are evaluated by a lightweight in-process scheduler (`rcron`). The scheduler ticks on a timer while the app is running. **If the app is closed, nothing fires.** This is intentional — Runix is a local desktop tool, not a daemon.

---

## Architecture notes

- **`src/model.rs`** — pure types. Serde derive. No I/O, no async. Every `NodeKind` gets a JSON round-trip test.
- **`src/executor.rs`** — sequential runner. Sync, not async. The user does not need concurrency, and the executor does not pretend to offer it.
- **`src/scheduler.rs`** — `rcron` tick loop driven from the main thread.
- **`src/storage.rs`** — file load/save with explicit error types.
- **`src/main.rs`** — Slint window, `slint::include_modules!()`, wires UI events to the executor via in-process channels; executor state flows back via `slint::invoke_from_event_loop`.

The Slint event loop and any Timers/Tokio futures are kept separate; executor updates are marshaled back to the UI thread explicitly. This is a structural requirement of Slint, not a preference.