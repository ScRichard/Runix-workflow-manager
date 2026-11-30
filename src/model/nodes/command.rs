use serde_json::{Value as JsonValue, json};

use crate::model::{
    CommandConfig, FlowNode, NodeCategory, NodeDefinition, NodeKind, NodeSetting, SettingValue,
};

#[derive(Debug, Default, Clone, Copy)]
pub struct CommandNode;

impl NodeDefinition for CommandNode {
    fn kind(&self) -> NodeKind {
        NodeKind::Command
    }

    fn category(&self) -> NodeCategory {
        NodeCategory::Flow
    }

    fn name(&self) -> &'static str {
        "System command"
    }

    fn description(&self) -> &'static str {
        "Runs a program with arguments in the selected working directory."
    }

    fn default_config(&self) -> JsonValue {
        json!({ "program": "", "args": [], "cwd": null })
    }

    fn values(&self) -> Vec<NodeSetting> {
        vec![
            NodeSetting {
                key: "program".to_string(),
                label: "Program".to_string(),
                description: "Executable or command to run".to_string(),
                value: SettingValue::String(String::new()),
            },
            NodeSetting {
                key: "args".to_string(),
                label: "Arguments".to_string(),
                description: "Space-separated arguments passed to the program".to_string(),
                value: SettingValue::String(String::new()),
            },
            NodeSetting {
                key: "cwd".to_string(),
                label: "Working directory".to_string(),
                description: "Optional directory in which the program runs".to_string(),
                value: SettingValue::String(String::new()),
            },
        ]
    }

    fn values_from_config(&self, config: &JsonValue) -> Vec<NodeSetting> {
        let command =
            serde_json::from_value::<CommandConfig>(config.clone()).unwrap_or(CommandConfig {
                program: String::new(),
                args: Vec::new(),
                cwd: None,
            });
        let mut values = self.values();
        values[0].value = SettingValue::String(command.program);
        values[1].value = SettingValue::String(command.args.join(" "));
        values[2].value = SettingValue::String(command.cwd.unwrap_or_default());
        values
    }

    fn config_from_values(&self, values: &[NodeSetting]) -> JsonValue {
        let mut program = String::new();
        let mut args = Vec::new();
        let mut cwd = None;

        for setting in values {
            if let SettingValue::String(value) = &setting.value {
                match setting.key.as_str() {
                    "program" => program = value.clone(),
                    "args" => {
                        args = value.split_whitespace().map(str::to_string).collect();
                    }
                    "cwd" if !value.trim().is_empty() => {
                        cwd = Some(value.trim().to_string());
                    }
                    _ => {}
                }
            }
        }

        serde_json::to_value(CommandConfig { program, args, cwd })
            .unwrap_or_else(|_| json!({ "program": "", "args": [], "cwd": null }))
    }
}

impl FlowNode for CommandNode {}
