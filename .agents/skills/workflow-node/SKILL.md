---
name: workflow-node
description: >
  Add a new NodeKind to Runix. Use when creating a new executable node type
  (system command, HTTP request, Python execution, branch, etc.).
metadata:
  version: "1.0"
---

## Steps
1. Add variant to `NodeKind` enum in `src/model.rs`.
2. Add Serde round-trip test.
3. Implement executor in `src/executor.rs` matching on `NodeKind`.
4. Add Slint node visual in `ui/app.slint` if custom properties needed.
5. Run `cargo test` and `cargo clippy -- -D warnings`.

## Constraints
- Executor: `fn execute(&self, ctx: &NodeCtx) -> Result<Value, NodeError>`
- No async. Sequential only.
- Errors via `thiserror`.

## Python node specifically
- Command: `python -u <script_path>` or `python -u -c <code>`.
- Use `std::process::Command` (sync) since executor is sync.
- Capture stdout/stderr with `output()`.