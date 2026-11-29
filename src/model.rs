use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Position {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase")]
pub enum NodeKind {
    ManualTrigger,
    CronTrigger,
    Command,
    Http,
    Python,
    Delay,
    Branch,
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
            nodes: vec![Node {
                id: "trigger".to_string(),
                kind: NodeKind::ManualTrigger,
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
        for kind in [
            NodeKind::ManualTrigger,
            NodeKind::CronTrigger,
            NodeKind::Command,
            NodeKind::Http,
            NodeKind::Python,
            NodeKind::Delay,
            NodeKind::Branch,
        ] {
            let json = serde_json::to_string(&kind).unwrap();
            let restored: NodeKind = serde_json::from_str(&json).unwrap();
            assert_eq!(kind, restored);
        }
    }
}
