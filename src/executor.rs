use crate::model::{Node, NodeKind};
use serde_json::{Value, json};
use std::process::Command as ProcessCommand;
use std::thread;
use std::time::Duration;
use thiserror::Error;

#[derive(Debug, Clone, Default)]
pub struct NodeCtx {
    pub workflow_id: String,
}

#[derive(Debug, Error)]
pub enum NodeError {
    #[error("missing or invalid '{field}' in node configuration")]
    Config { field: &'static str },
    #[error("failed to start process '{program}': {source}")]
    Process {
        program: String,
        #[source]
        source: std::io::Error,
    },
    #[error("unsupported node kind: {0:?}")]
    Unsupported(NodeKind),
}

pub struct WorkflowExecutor;

impl WorkflowExecutor {
    pub fn execute(&self, node: &Node, ctx: &NodeCtx) -> Result<Value, NodeError> {
        let _workflow_id = &ctx.workflow_id;
        match node.kind {
            NodeKind::ManualTrigger => Ok(json!({ "triggered": true })),
            NodeKind::CronTrigger => Ok(json!({ "triggered": true })),
            NodeKind::Command => execute_command(node),
            NodeKind::Http => Err(NodeError::Unsupported(NodeKind::Http)),
            NodeKind::Python => execute_python(node),
            NodeKind::Delay => execute_delay(node),
            NodeKind::Branch => execute_branch(node),
        }
    }
}

fn execute_command(node: &Node) -> Result<Value, NodeError> {
    let program = node
        .config
        .get("program")
        .and_then(Value::as_str)
        .ok_or(NodeError::Config { field: "program" })?;
    let args = node
        .config
        .get("args")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_str).collect::<Vec<_>>())
        .unwrap_or_default();

    let output = ProcessCommand::new(program)
        .args(args)
        .output()
        .map_err(|source| NodeError::Process {
            program: program.to_string(),
            source,
        })?;

    Ok(json!({
        "success": output.status.success(),
        "stdout": String::from_utf8_lossy(&output.stdout),
        "stderr": String::from_utf8_lossy(&output.stderr),
    }))
}

fn execute_python(node: &Node) -> Result<Value, NodeError> {
    let mut command = ProcessCommand::new("python");
    command.arg("-u");

    if let Some(script) = node.config.get("script").and_then(Value::as_str) {
        command.arg(script);
    } else if let Some(code) = node.config.get("code").and_then(Value::as_str) {
        command.args(["-c", code]);
    } else {
        return Err(NodeError::Config {
            field: "script or code",
        });
    }

    let output = command.output().map_err(|source| NodeError::Process {
        program: "python".to_string(),
        source,
    })?;

    Ok(json!({
        "success": output.status.success(),
        "stdout": String::from_utf8_lossy(&output.stdout),
        "stderr": String::from_utf8_lossy(&output.stderr),
    }))
}

fn execute_delay(node: &Node) -> Result<Value, NodeError> {
    let millis = node
        .config
        .get("milliseconds")
        .and_then(Value::as_u64)
        .ok_or(NodeError::Config {
            field: "milliseconds",
        })?;
    thread::sleep(Duration::from_millis(millis));
    Ok(json!({ "elapsed_milliseconds": millis }))
}

fn execute_branch(node: &Node) -> Result<Value, NodeError> {
    let value = node
        .config
        .get("value")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    Ok(json!({ "branch": value }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{NodeKind, Position};
    use serde_json::json;

    fn node(kind: NodeKind, config: Value) -> Node {
        Node {
            id: "node".to_string(),
            kind,
            position: Position { x: 0.0, y: 0.0 },
            config,
        }
    }

    #[test]
    fn executes_delay_node() {
        let node = node(NodeKind::Delay, json!({ "milliseconds": 1 }));
        let result = WorkflowExecutor
            .execute(&node, &NodeCtx::default())
            .unwrap();
        assert_eq!(result["elapsed_milliseconds"], 1);
    }

    #[test]
    fn executes_branch_node() {
        let node = node(NodeKind::Branch, json!({ "value": true }));
        let result = WorkflowExecutor
            .execute(&node, &NodeCtx::default())
            .unwrap();
        assert_eq!(result["branch"], true);
    }
}
