use serde_json::{Value as JsonValue, json};

use crate::model::{
    NodeCategory, NodeDefinition, NodeKind, NodeSetting, SettingValue, Trigger,
    value::{BooleanValue, Mode, ModeValue, StringValue},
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
                value: SettingValue::Boolean(BooleanValue::new(
                    "Enabled",
                    "Whether this trigger is active",
                    true,
                )),
            },
            NodeSetting {
                key: "mode".to_string(),
                label: "Trigger mode".to_string(),
                value: SettingValue::Mode(
                    ModeValue::new(
                        "Trigger mode",
                        "Choose manual execution or a CRON schedule",
                        Mode::Manual,
                    )
                    .with_options(vec![Mode::Manual, Mode::Cron]),
                ),
            },
            NodeSetting {
                key: "cron".to_string(),
                label: "CRON expression".to_string(),
                value: SettingValue::String(StringValue::new(
                    "CRON expression",
                    "Six-field CRON expression used in scheduled mode",
                    "0 */5 * * * *".to_string(),
                )),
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
        values[0].value = SettingValue::Boolean(BooleanValue::new(
            "Enabled",
            "Whether this trigger is active",
            enabled,
        ));
        values[1].value = SettingValue::Mode(
            ModeValue::new(
                "Trigger mode",
                "Choose manual execution or a CRON schedule",
                mode,
            )
            .with_options(vec![Mode::Manual, Mode::Cron]),
        );
        values[2].value = SettingValue::String(StringValue::new(
            "CRON expression",
            "Six-field CRON expression used in scheduled mode",
            cron.to_string(),
        ));
        values
    }
}

impl Trigger for StartNode {}
