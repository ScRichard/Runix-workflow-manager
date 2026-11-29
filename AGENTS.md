# Runix-workflow-manager — Agent Instructions

Native desktop workflow automation. Single Rust binary.
Slint UI + slint-node-editor, JSON file persistence, no server process.
Features: visual nodes, CRON scheduling + manual trigger, system commands,
API calls, Python execution.

## Build & Test
- Build: `cargo build`
- Run: `cargo run`
- Test: `cargo test`
- Lint: `cargo clippy -- -D warnings`
- Format: `cargo fmt`

## Architecture
- `src/model.rs` — Workflow, Node, Edge, NodeKind. Serde derive. Pure types, no I/O.
- `src/executor.rs` — Sequential node runner. **No async concurrency.**
- `src/scheduler.rs` — `rcron` tick loop. Fires only while app is running.
- `src/storage.rs` — JSON load/save. Path: `flows/*.json`.
- `ui/app.slint` — NodeEditor component, node visuals.
- `build.rs` — `slint_build::compile("ui/app.slint")`.

## Rules
- Model types must be Serde round-trip testable.
- Executor is sequential by design. Do NOT introduce tokio::spawn or concurrent execution.
- Flows live in `flows/` as JSON. No SQLite, no database, no HTTP server.
- Python execution: spawn `python -u <script>` as subprocess. Do NOT add pyo3 or rustpython.
- CRON: use `rcron` crate. Tick in main loop. Cron fires only while app is open.
- Slint ↔ executor communication: in-process channels. No network layer.
- slint-node-editor is the graph surface. Do not build custom drag/connection logic.

## Boundaries — NEVER
- Never add a web server (axum/actix/warp).
- Never add SQLite, Postgres, or any database dependency.
- Never introduce concurrency primitives for workflow execution.
- Never add pyo3 or rustpython without explicit user approval.
- Never modify `flows/` files during tests; use `tempfile`.