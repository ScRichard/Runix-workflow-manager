use serde_json::{Value as JsonValue, json};

use crate::model::{
    DelayConfig, FlowNode, NodeCategory, NodeDefinition, NodeKind, NodeSetting, SettingValue,
    value::IntValue,
};

#[derive(Debug, Default, Clone, Copy)]
pub struct DelayNode;

impl NodeDefinition for DelayNode {
    fn kind(&self) -> NodeKind {
        NodeKind::Delay
    }

    fn category(&self) -> NodeCategory {
        NodeCategory::Flow
    }

    fn name(&self) -> &'static str {
        "Delay"
    }

    fn description(&self) -> &'static str {
        "Waits for the configured number of milliseconds before continuing."
    }

    fn default_config(&self) -> JsonValue {
        json!({ "duration_ms": 1000 })
    }

    fn values(&self) -> Vec<NodeSetting> {
        vec![NodeSetting {
            key: "duration_ms".to_string(),
            label: "Duration (ms)".to_string(),
            value: SettingValue::Int(IntValue::new(
                "Duration (ms)",
                "How long this node waits before continuing",
                1000,
            )),
        }]
    }

    fn values_from_config(&self, config: &JsonValue) -> Vec<NodeSetting> {
        let duration = serde_json::from_value::<DelayConfig>(config.clone())
            .map(|config| config.duration_ms)
            .unwrap_or(1000);
        vec![NodeSetting {
            key: "duration_ms".to_string(),
            label: "Duration (ms)".to_string(),
            value: SettingValue::Int(IntValue::new(
                "Duration (ms)",
                "How long this node waits before continuing",
                i64::try_from(duration).unwrap_or(i64::MAX),
            )),
        }]
    }
}

impl FlowNode for DelayNode {}
