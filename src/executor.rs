use crate::model::{CommandConfig, DelayConfig, Node, NodeKind, Workflow};
use std::{
    collections::HashSet,
    process::Command as ProcessCommand,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};
#[cfg(windows)]
use std::{fs, path::PathBuf};
use thiserror::Error;

const DELAY_CANCEL_INTERVAL: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeOutput {
    pub success: bool,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl NodeOutput {
    fn success() -> Self {
        Self {
            success: true,
            exit_code: None,
            stdout: String::new(),
            stderr: String::new(),
        }
    }
}

#[derive(Debug, Error)]
pub enum NodeError {
    #[error("invalid node configuration: {0}")]
    Config(#[from] serde_json::Error),
    #[error("invalid node configuration: {0}")]
    InvalidConfig(String),
    #[error("failed to start process '{program}': {source}")]
    SpawnFailed {
        program: String,
        #[source]
        source: std::io::Error,
    },
    #[error("I/O error while executing node: {0}")]
    Io(#[source] std::io::Error),
    #[error("execution cancelled")]
    Cancelled,
}

#[derive(Debug, Error)]
pub enum FlowError {
    #[error("start node '{0}' was not found")]
    StartNodeMissing(String),
    #[error("workflow contains a cycle at node '{0}'")]
    Cycle(String),
    #[error("node '{node_id}' failed: {message}")]
    NodeFailed { node_id: String, message: String },
    #[error(transparent)]
    Node(#[from] NodeError),
    #[error("execution cancelled")]
    Cancelled,
}

#[derive(Debug, Clone)]
pub enum NodeState {
    Running(String),
    Success(String, NodeOutput),
    Failed(String, String),
    Warning(String),
    Cancelled,
    Completed,
}

pub fn execute_node(node: &Node, cancelled: &AtomicBool) -> Result<NodeOutput, NodeError> {
    match node.kind {
        NodeKind::Start => Ok(NodeOutput::success()),
        NodeKind::Delay => {
            let config: DelayConfig = serde_json::from_value(node.config.clone())?;
            let mut remaining = Duration::from_millis(config.duration_ms);
            while !remaining.is_zero() {
                if cancelled.load(Ordering::Relaxed) {
                    return Err(NodeError::Cancelled);
                }
                let interval = remaining.min(DELAY_CANCEL_INTERVAL);
                thread::sleep(interval);
                remaining = remaining.saturating_sub(interval);
            }
            if cancelled.load(Ordering::Relaxed) {
                return Err(NodeError::Cancelled);
            }
            Ok(NodeOutput::success())
        }
        NodeKind::Command => {
            let config: CommandConfig = serde_json::from_value(node.config.clone())?;
            if config.program.trim().is_empty() {
                return Err(NodeError::InvalidConfig(
                    "program must not be empty".to_string(),
                ));
            }

            #[cfg(windows)]
            if config.program.eq_ignore_ascii_case("mkdir")
                || config.program.eq_ignore_ascii_case("md")
            {
                if config.args.len() != 1 {
                    return Err(NodeError::InvalidConfig(
                        "mkdir requires exactly one directory path".to_string(),
                    ));
                }
                let directory = PathBuf::from(&config.args[0]);
                let directory = config
                    .cwd
                    .as_ref()
                    .map_or(directory.clone(), |cwd| PathBuf::from(cwd).join(directory));
                fs::create_dir_all(directory).map_err(NodeError::Io)?;
                return Ok(NodeOutput {
                    success: true,
                    exit_code: Some(0),
                    stdout: String::new(),
                    stderr: String::new(),
                });
            }

            let mut command = ProcessCommand::new(&config.program);
            command.args(&config.args);
            if let Some(cwd) = &config.cwd {
                command.current_dir(cwd);
            }
            let output = command.output().map_err(|source| {
                if source.kind() == std::io::ErrorKind::NotFound {
                    NodeError::SpawnFailed {
                        program: config.program.clone(),
                        source,
                    }
                } else {
                    NodeError::Io(source)
                }
            })?;

            Ok(NodeOutput {
                success: output.status.success(),
                exit_code: output.status.code(),
                stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
                stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            })
        }
    }
}

pub fn execute_workflow(
    workflow: &Workflow,
    start_node_id: &str,
    cancelled: &AtomicBool,
    mut on_state: impl FnMut(NodeState),
) -> Result<(), FlowError> {
    let mut current_id = start_node_id.to_string();
    let mut visited = HashSet::new();

    loop {
        if cancelled.load(Ordering::Relaxed) {
            on_state(NodeState::Cancelled);
            return Err(FlowError::Cancelled);
        }
        if !visited.insert(current_id.clone()) {
            on_state(NodeState::Failed(
                current_id.clone(),
                format!("workflow cycle detected at node {current_id}"),
            ));
            return Err(FlowError::Cycle(current_id));
        }

        let node = workflow
            .nodes
            .iter()
            .find(|node| node.id == current_id)
            .ok_or_else(|| FlowError::StartNodeMissing(current_id.clone()))?;
        on_state(NodeState::Running(node.id.clone()));

        let output = match execute_node(node, cancelled) {
            Ok(output) => output,
            Err(NodeError::Cancelled) => {
                on_state(NodeState::Cancelled);
                return Err(FlowError::Cancelled);
            }
            Err(error) => {
                let message = error.to_string();
                on_state(NodeState::Failed(node.id.clone(), message.clone()));
                return Err(FlowError::NodeFailed {
                    node_id: node.id.clone(),
                    message,
                });
            }
        };
        if !output.success {
            let message = format!(
                "process exited with code {:?}; stdout: {}; stderr: {}",
                output.exit_code,
                output.stdout.trim(),
                output.stderr.trim()
            );
            on_state(NodeState::Failed(node.id.clone(), message.clone()));
            return Err(FlowError::NodeFailed {
                node_id: node.id.clone(),
                message,
            });
        }
        on_state(NodeState::Success(node.id.clone(), output));

        if cancelled.load(Ordering::Relaxed) {
            on_state(NodeState::Cancelled);
            return Err(FlowError::Cancelled);
        }

        if node.kind == NodeKind::Start
            && !node
                .config
                .get("enabled")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(true)
        {
            on_state(NodeState::Completed);
            return Ok(());
        }

        let mut outgoing = workflow.edges.iter().filter(|edge| edge.from == current_id);
        let Some(edge) = outgoing.next() else {
            break;
        };
        if outgoing.next().is_some() {
            on_state(NodeState::Warning(format!(
                "node '{current_id}' has multiple outgoing edges; using the first"
            )));
        }
        current_id = edge.to.clone();
    }

    on_state(NodeState::Completed);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Edge, Position};
    use serde_json::json;
    use std::time::Instant;

    fn node(id: &str, kind: NodeKind, config: serde_json::Value) -> Node {
        Node {
            id: id.to_string(),
            kind,
            position: Position { x: 0.0, y: 0.0 },
            config,
        }
    }

    fn command_config(program: &str, args: &[&str]) -> serde_json::Value {
        json!({ "program": program, "args": args })
    }

    #[test]
    fn delay_1ms_completes() {
        let delay = node("delay", NodeKind::Delay, json!({ "duration_ms": 1 }));
        let started = Instant::now();
        execute_node(&delay, &AtomicBool::new(false)).unwrap();
        assert!(started.elapsed() >= Duration::from_millis(1));
    }

    #[test]
    fn delay_observes_cancellation() {
        let delay = node("delay", NodeKind::Delay, json!({ "duration_ms": 1000 }));
        let cancelled = AtomicBool::new(true);
        assert!(matches!(
            execute_node(&delay, &cancelled),
            Err(NodeError::Cancelled)
        ));
    }

    #[test]
    fn command_echo_succeeds() {
        #[cfg(windows)]
        let (program, args) = ("cmd", vec!["/C", "echo hello"]);
        #[cfg(not(windows))]
        let (program, args) = ("sh", vec!["-c", "echo hello"]);

        let command = node("command", NodeKind::Command, command_config(program, &args));
        let output = execute_node(&command, &AtomicBool::new(false)).unwrap();
        assert!(output.success);
        assert!(output.stdout.contains("hello"));
    }

    #[test]
    fn command_nonexistent_program_returns_spawn_error() {
        let command = node(
            "command",
            NodeKind::Command,
            command_config("definitely-not-a-real-binary-xyz", &[]),
        );
        assert!(matches!(
            execute_node(&command, &AtomicBool::new(false)),
            Err(NodeError::SpawnFailed { .. })
        ));
    }

    #[test]
    fn command_nonzero_exit_reports_failure() {
        #[cfg(windows)]
        let (program, args) = ("cmd", vec!["/C", "exit 1"]);
        #[cfg(not(windows))]
        let (program, args) = ("sh", vec!["-c", "exit 1"]);

        let command = node("command", NodeKind::Command, command_config(program, &args));
        let output = execute_node(&command, &AtomicBool::new(false)).unwrap();
        assert!(!output.success);
        assert_eq!(output.exit_code, Some(1));
    }

    #[cfg(windows)]
    #[test]
    fn command_mkdir_creates_directory_in_configured_working_directory() {
        let directory = tempfile::tempdir().unwrap();
        let command = node(
            "command",
            NodeKind::Command,
            json!({
                "program": "mkdir",
                "args": ["created"],
                "cwd": directory.path().to_string_lossy()
            }),
        );
        let output = execute_node(&command, &AtomicBool::new(false)).unwrap();
        assert!(output.success);
        assert_eq!(output.exit_code, Some(0));
        assert!(directory.path().join("created").is_dir());
    }

    #[test]
    fn workflow_runs_nodes_sequentially_and_stops_on_command_failure() {
        #[cfg(windows)]
        let (program, args) = ("cmd", vec!["/C", "exit 1"]);
        #[cfg(not(windows))]
        let (program, args) = ("sh", vec!["-c", "exit 1"]);
        let workflow = Workflow {
            id: "test".to_string(),
            name: "Test".to_string(),
            version: crate::model::WORKFLOW_VERSION,
            nodes: vec![
                node("start", NodeKind::Start, json!({})),
                node("command", NodeKind::Command, command_config(program, &args)),
                node("later", NodeKind::Delay, json!({ "duration_ms": 0 })),
            ],
            edges: vec![
                Edge {
                    from: "start".into(),
                    to: "command".into(),
                },
                Edge {
                    from: "command".into(),
                    to: "later".into(),
                },
            ],
        };
        let mut states = Vec::new();
        let result = execute_workflow(&workflow, "start", &AtomicBool::new(false), |state| {
            states.push(state)
        });
        assert!(matches!(result, Err(FlowError::NodeFailed { .. })));
        assert!(states.iter().any(|state| matches!(
            state,
            NodeState::Failed(id, _) if id == "command"
        )));
        assert!(!states.iter().any(|state| matches!(
            state,
            NodeState::Running(id) if id == "later"
        )));
    }

    #[test]
    fn workflow_success_runs_single_path_and_warns_on_extra_edges() {
        let workflow = Workflow {
            id: "test".to_string(),
            name: "Test".to_string(),
            version: crate::model::WORKFLOW_VERSION,
            nodes: vec![
                node("start", NodeKind::Start, json!({ "enabled": true })),
                node("delay", NodeKind::Delay, json!({ "duration_ms": 0 })),
                node("extra", NodeKind::Delay, json!({ "duration_ms": 0 })),
            ],
            edges: vec![
                Edge {
                    from: "start".into(),
                    to: "delay".into(),
                },
                Edge {
                    from: "start".into(),
                    to: "extra".into(),
                },
            ],
        };
        let mut states = Vec::new();
        execute_workflow(&workflow, "start", &AtomicBool::new(false), |state| {
            states.push(state)
        })
        .unwrap();
        assert!(states.iter().any(|state| matches!(
            state,
            NodeState::Warning(message) if message.contains("multiple outgoing edges")
        )));
        assert!(states.iter().any(|state| matches!(
            state,
            NodeState::Running(id) if id == "delay"
        )));
        assert!(!states.iter().any(|state| matches!(
            state,
            NodeState::Running(id) if id == "extra"
        )));
        assert!(matches!(states.last(), Some(NodeState::Completed)));
    }
}
