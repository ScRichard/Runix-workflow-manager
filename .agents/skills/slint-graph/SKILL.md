---
name: slint-graph
description: >
  Wire a workflow graph feature into the Slint UI using slint-node-editor.
  Use when connecting graph edits to the model or adding visual states.
metadata:
  version: "1.0"
---

## Integration
- `NodeEditorSetup::new(|dragged, dx, dy| { commit_drag(...) })` + `wire_node_editor!(window, setup)`.
- Application owns node/link models. Library provides geometry and hit testing.
- `slint::include_modules!()` in main.rs after build.rs compiles app.slint.

## Rules
- One NodeEditor per window.
- New visual states (running, success, failure) in `ui/app.slint`.
- No custom drag logic; use library helpers.