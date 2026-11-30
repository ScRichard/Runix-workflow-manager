use serde_json::{Value as JsonValue, json};

use crate::model::{
    CommandConfig, FlowNode, NodeCategory, NodeDefinition, NodeKind, NodeSetting, SettingValue,
    value::StringValue,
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
                value: SettingValue::String(StringValue::new(
                    "Program",
                    "Executable or command to run",
                    String::new(),
                )),
            },
            NodeSetting {
                key: "args".to_string(),
                label: "Arguments".to_string(),
                value: SettingValue::String(StringValue::new(
                    "Arguments",
                    "Space-separated arguments passed to the program",
                    String::new(),
                )),
            },
            NodeSetting {
                key: "cwd".to_string(),
                label: "Working directory".to_string(),
                value: SettingValue::String(StringValue::new(
                    "Working directory",
                    "Optional directory in which the program runs",
                    String::new(),
                )),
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
        values[0].value = SettingValue::String(StringValue::new(
            "Program",
            "Executable or command to run",
            command.program,
        ));
        values[1].value = SettingValue::String(StringValue::new(
            "Arguments",
            "Space-separated arguments passed to the program",
            command.args.join(" "),
        ));
        values[2].value = SettingValue::String(StringValue::new(
            "Working directory",
            "Optional directory in which the program runs",
            command.cwd.unwrap_or_default(),
        ));
        values
    }
}

impl FlowNode for CommandNode {}
