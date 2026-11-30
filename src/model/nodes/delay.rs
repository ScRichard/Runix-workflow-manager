use serde_json::{Value as JsonValue, json};

use crate::model::{
    DelayConfig, FlowNode, NodeCategory, NodeDefinition, NodeKind, NodeSetting, SettingValue,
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
            description: "How long this node waits before continuing".to_string(),
            value: SettingValue::Int(1000),
        }]
    }

    fn values_from_config(&self, config: &JsonValue) -> Vec<NodeSetting> {
        let duration = serde_json::from_value::<DelayConfig>(config.clone())
            .map(|config| config.duration_ms)
            .unwrap_or(1000);
        vec![NodeSetting {
            key: "duration_ms".to_string(),
            label: "Duration (ms)".to_string(),
            description: "How long this node waits before continuing".to_string(),
            value: SettingValue::Int(i64::try_from(duration).unwrap_or(i64::MAX)),
        }]
    }

    fn config_from_values(&self, values: &[NodeSetting]) -> JsonValue {
        let duration_ms = values
            .iter()
            .find(|setting| setting.key == "duration_ms")
            .and_then(|setting| match &setting.value {
                SettingValue::Int(value) if *value >= 0 => u64::try_from(*value).ok(),
                _ => None,
            })
            .unwrap_or(1000);

        json!({ "duration_ms": duration_ms })
    }
}

impl FlowNode for DelayNode {}
