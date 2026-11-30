use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const WORKFLOW_VERSION: u32 = 1;

fn default_workflow_version() -> u32 {
    WORKFLOW_VERSION
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Position {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase")]
pub enum NodeKind {
    #[serde(alias = "ManualTrigger", alias = "CronTrigger")]
    Start,
    Command,
    Delay,
}

fn default_duration_ms() -> u64 {
    1000
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DelayConfig {
    #[serde(default = "default_duration_ms")]
    pub duration_ms: u64,
}

impl Default for DelayConfig {
    fn default() -> Self {
        Self {
            duration_ms: default_duration_ms(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommandConfig {
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Node {
    pub id: String,
    pub kind: NodeKind,
    pub position: Position,
    #[serde(default)]
    pub config: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Edge {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Workflow {
    pub id: String,
    pub name: String,
    #[serde(default = "default_workflow_version")]
    pub version: u32,
    #[serde(default)]
    pub nodes: Vec<Node>,
    #[serde(default)]
    pub edges: Vec<Edge>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workflow_round_trips_through_json() {
        let workflow = Workflow {
            id: "example".to_string(),
            name: "Example flow".to_string(),
            version: WORKFLOW_VERSION,
            nodes: vec![Node {
                id: "trigger".to_string(),
                kind: NodeKind::Start,
                position: Position { x: 40.0, y: 80.0 },
                config: Value::Object(Default::default()),
            }],
            edges: Vec::new(),
        };

        let json = serde_json::to_string(&workflow).unwrap();
        let restored: Workflow = serde_json::from_str(&json).unwrap();
        assert_eq!(workflow, restored);
    }

    #[test]
    fn every_node_kind_round_trips() {
        for kind in [NodeKind::Start, NodeKind::Command, NodeKind::Delay] {
            let json = serde_json::to_string(&kind).unwrap();
            let restored: NodeKind = serde_json::from_str(&json).unwrap();
            assert_eq!(kind, restored);
        }
    }

    #[test]
    fn old_workflows_default_to_version_one() {
        let workflow: Workflow =
            serde_json::from_str(r#"{"id":"old","name":"Old flow","nodes":[],"edges":[]}"#)
                .unwrap();
        assert_eq!(workflow.version, WORKFLOW_VERSION);
    }

    #[test]
    fn legacy_trigger_kinds_load_as_start() {
        assert_eq!(
            serde_json::from_str::<NodeKind>("\"ManualTrigger\"").unwrap(),
            NodeKind::Start
        );
        assert_eq!(
            serde_json::from_str::<NodeKind>("\"CronTrigger\"").unwrap(),
            NodeKind::Start
        );
    }

    #[test]
    fn delay_config_round_trips_and_defaults_to_one_second() {
        let config = DelayConfig { duration_ms: 2500 };
        let json = serde_json::to_string(&config).unwrap();
        assert_eq!(json, r#"{"duration_ms":2500}"#);
        assert_eq!(serde_json::from_str::<DelayConfig>(&json).unwrap(), config);
        assert_eq!(
            serde_json::from_str::<DelayConfig>("{}").unwrap(),
            DelayConfig::default()
        );
    }

    #[test]
    fn command_config_round_trips_with_and_without_args() {
        let with_args = CommandConfig {
            program: "echo".to_string(),
            args: vec!["hello".to_string()],
            cwd: Some("flows".to_string()),
        };
        let json = serde_json::to_string(&with_args).unwrap();
        assert_eq!(
            serde_json::from_str::<CommandConfig>(&json).unwrap(),
            with_args
        );

        let without_args = CommandConfig {
            program: "echo".to_string(),
            args: Vec::new(),
            cwd: None,
        };
        let json = serde_json::to_string(&without_args).unwrap();
        assert_eq!(
            serde_json::from_str::<CommandConfig>(&json).unwrap(),
            without_args
        );
    }
}
