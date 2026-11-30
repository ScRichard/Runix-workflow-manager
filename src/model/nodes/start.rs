use serde_json::{Value as JsonValue, json};

use crate::model::{
    Mode, NodeCategory, NodeDefinition, NodeKind, NodeSetting, SettingValue, Trigger,
};

#[derive(Debug, Default, Clone, Copy)]
pub struct StartNode;

impl NodeDefinition for StartNode {
    fn kind(&self) -> NodeKind {
        NodeKind::Start
    }

    fn category(&self) -> NodeCategory {
        NodeCategory::Trigger
    }

    fn name(&self) -> &'static str {
        "Start trigger"
    }

    fn description(&self) -> &'static str {
        "Starts a workflow manually or on a CRON schedule."
    }

    fn default_config(&self) -> JsonValue {
        json!({ "enabled": true, "mode": "Manual", "cron": "0 */5 * * * *" })
    }

    fn values(&self) -> Vec<NodeSetting> {
        vec![
            NodeSetting {
                key: "enabled".to_string(),
                label: "Enabled".to_string(),
                description: "Whether this trigger is active".to_string(),
                value: SettingValue::Boolean(true),
            },
            NodeSetting {
                key: "mode".to_string(),
                label: "Trigger mode".to_string(),
                description: "Choose manual execution or a CRON schedule".to_string(),
                value: SettingValue::Mode(Mode::Manual),
            },
            NodeSetting {
                key: "cron".to_string(),
                label: "CRON expression".to_string(),
                description: "Six-field CRON expression used in scheduled mode".to_string(),
                value: SettingValue::String("0 */5 * * * *".to_string()),
            },
        ]
    }

    fn values_from_config(&self, config: &JsonValue) -> Vec<NodeSetting> {
        let enabled = config
            .get("enabled")
            .and_then(JsonValue::as_bool)
            .unwrap_or(true);
        let mode = if config.get("mode").and_then(JsonValue::as_str) == Some("Cron")
            || config.get("expression").is_some()
        {
            Mode::Cron
        } else {
            Mode::Manual
        };
        let cron = config
            .get("cron")
            .or_else(|| config.get("expression"))
            .and_then(JsonValue::as_str)
            .unwrap_or("0 */5 * * * *");

        let mut values = self.values();
        values[0].value = SettingValue::Boolean(enabled);
        values[1].value = SettingValue::Mode(mode);
        values[2].value = SettingValue::String(cron.to_string());
        values
    }

    fn config_from_values(&self, values: &[NodeSetting]) -> JsonValue {
        let mut enabled = true;
        let mut mode = Mode::Manual;
        let mut cron = "0 */5 * * * *".to_string();

        for setting in values {
            match (setting.key.as_str(), &setting.value) {
                ("enabled", SettingValue::Boolean(value)) => enabled = *value,
                ("mode", SettingValue::Mode(value)) => mode = *value,
                ("cron", SettingValue::String(value)) => cron = value.clone(),
                _ => {}
            }
        }

        json!({
            "enabled": enabled,
            "mode": if mode == Mode::Cron { "Cron" } else { "Manual" },
            "cron": cron,
        })
    }
}

impl Trigger for StartNode {}
