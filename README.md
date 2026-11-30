# Runix-workflow-manager

A lightweight local workflow automation tool with a visual graph editor, one Start node per flow, system commands, and delays.

Each flow has exactly one **Start** node, configured for manual or CRON mode, followed by any number of **Command** and **Delay** nodes.

---

## What it is

Runix-workflow-manager is a **native desktop application** (single Rust binary) for building and running small automation workflows on your own machine. You wire nodes together visually, trigger a flow manually or on a CRON schedule, and watch execution states update in the UI.

It is deliberately **not** a server, not multi-user, and not distributed. It is the simplest thing that does the job locally.

### Features (v1 scope)

- **Visual graph editor** — drag nodes, connect them, pan/zoom, powered by [`slint-node-editor`](https://github.com/tilladam/slint-node-editor).
- **Start** — one per flow, with enabled/disabled state and manual or CRON mode.
- **Node types** — Start, system Command, and Delay.
- **Live execution state** — nodes light up as they run, succeed, or fail.
- **JSON persistence** — flows are loaded from and saved as human-readable `.json` files in `flows/`.
- **Named, versioned flows** — the workflow name is editable, format versions are detected on load, and older files without a version are treated as version 1.
- **CRON scheduling** — enabled CRON Start nodes trigger their flow while Runix is open; manual flows still run when you press Run.
- **Safe flow switching** — Open uses a JSON-only file picker, and Open/New/Reload ask what to do with unsaved changes.
- **Sequential execution** — one background worker keeps the UI responsive while a flow runs.
- **Run controls** — run or stop the selected flow and reload saved flows without restarting.
- **Node editor** — right-click a node to edit it in the bottom panel; use its ALT badge to show its execution summary.

### Explicit non-goals

These are out of scope by design, not by omission:

- No web server, no browser UI, no remote access.
- No database (SQLite or otherwise). JSON files are the store.
- No concurrent workflow execution. Runs are sequential.
- No background daemon. CRON triggers run only while the desktop app is open.

---

## Requirements

- **Rust** ≥ 1.95 (Slint requirement; `slint-node-editor` requires ≥ 1.92). Verified on `rustc 1.100.1`.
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

Each workflow is one JSON file. The Open picker accepts JSON files only. The schema is owned by `src/model.rs`; this section documents it as a contract.

```json
{
  "id": "example",
  "name": "Example flow",
  "version": 1,
  "nodes": [
    {
      "id": "start",
      "kind": "Start",
      "position": { "x": 40.0, "y": 80.0 },
      "config": {
        "enabled": true,
        "mode": "Manual",
        "cron": ""
      }
    },
    {
      "id": "hello",
      "kind": "Command",
      "position": { "x": 280.0, "y": 80.0 },
      "config": { "program": "echo", "args": ["hello"], "cwd": null }
    }
  ],
  "edges": [
    { "from": "start", "to": "hello" }
  ]
}
```

The Start node is required exactly once in a saved flow and cannot have incoming links. Its `mode` is `Manual` or `Cron`; the `cron` field is used in CRON mode.

### Node kinds

| Kind | Purpose | Status |
|---|---|---|
| Kind | Purpose |
|---|---|
| `Start` | Required flow entry point; manual or CRON mode |
| `Command` | Run a system program with arguments and an optional working directory |
| `Delay` | Wait for `duration_ms` milliseconds (defaults to 1000) |

Command-node editor arguments are space-separated; quoting/grouping arguments containing spaces is not supported. A non-zero exit code marks the node and flow as failed and displays the captured exit code, stdout, and stderr. Stop cancels Delay nodes in intervals of at most 50 ms and stops before the next node. A running system command cannot be cancelled portably, so Stop takes effect after that command exits.

On Windows, `mkdir <directory>` (or `md <directory>`) is handled as directory creation because it is a shell builtin, not a standalone executable. Other commands are launched directly as programs; use `cmd` with `/C` in Args for other Windows shell builtins.

On startup, Runix scans `flows/*.json`; invalid files are reported to stderr and skipped. A missing `version` field means version 1; unsupported format versions are rejected with an error. An enabled Start node in CRON mode schedules the flow while Runix is open. The Run button executes the active flow immediately; CRON can also trigger it on schedule. The example flow uses `*/20 * * * * *` to run every 20 seconds.

Open uses a native file picker restricted to `.json` files. New flows start with a single Start node; Save prompts for a JSON destination and uses the workflow name as the suggested filename. Open, New, and Reload show a Save/Discard/Cancel prompt when the current flow has unsaved edits.

---

## CRON configuration

CRON expressions can be configured on the Start node and are saved with the flow. Scheduled CRON runs fire only while the app is running. Runix is a local desktop tool, not a daemon.

---

## Architecture notes

- **`src/model.rs`** — pure types. Serde derive. No I/O, no async. Every `NodeKind` gets a JSON round-trip test.
- **`src/executor.rs`** — sequential runner. Sync, not async. The user does not need concurrency, and the executor does not pretend to offer it.
- **`src/scheduler.rs`** — in-process `rcron` scheduler support.
- **`src/storage.rs`** — file load/save with explicit error types.
- **`src/main.rs`** — Slint window, `slint::include_modules!()`, wires UI events to the executor via in-process channels; executor state flows back via `slint::invoke_from_event_loop`.

The Slint event loop and any Timers/Tokio futures are kept separate; executor updates are marshaled back to the UI thread explicitly. This is a structural requirement of Slint, not a preference.