use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;

use super::Position;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase")]
pub enum NodeKind {
    #[serde(alias = "ManualTrigger", alias = "CronTrigger")]
    Start,
    Command,
    Delay,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Node {
    pub id: String,
    pub kind: NodeKind,
    pub position: Position,
    #[serde(default)]
    pub config: JsonValue,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeCategory {
    Trigger,
    Flow,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase")]
pub enum Mode {
    Manual,
    Cron,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct NodeSetting {
    pub key: String,
    pub label: String,
    pub description: String,
    pub value: SettingValue,
}

pub type NodeValue = NodeSetting;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum SettingValue {
    Boolean(bool),
    String(String),
    Int(i64),
    Float(f64),
    Mode(Mode),
}

pub trait NodeDefinition {
    fn kind(&self) -> NodeKind;
    fn category(&self) -> NodeCategory;
    fn name(&self) -> &'static str;
    fn description(&self) -> &'static str;
    fn default_config(&self) -> JsonValue;
    fn values(&self) -> Vec<NodeValue>;

    fn values_from_config(&self, _config: &JsonValue) -> Vec<NodeValue> {
        self.values()
    }

    fn config_from_values(&self, _values: &[NodeSetting]) -> JsonValue {
        self.default_config()
    }

    fn settings(&self) -> Vec<NodeSetting> {
        self.values()
    }
}

pub trait Trigger: NodeDefinition {}

pub trait FlowNode: NodeDefinition {}
