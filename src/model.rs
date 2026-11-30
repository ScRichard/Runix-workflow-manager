mod manager;
mod node;
mod nodes;
mod workflow;

pub use manager::NodeManager;
pub use node::{
    CommandConfig, DelayConfig, FlowNode, Mode, Node, NodeCategory, NodeDefinition, NodeKind,
    NodeSetting, NodeValue, SettingValue, Trigger,
};
pub use nodes::{CommandNode, DelayNode, StartNode};
pub use workflow::{Edge, Position, WORKFLOW_VERSION, Workflow};

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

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

    #[test]
    fn typed_setting_values_round_trip() {
        let values = [
            SettingValue::Boolean(true),
            SettingValue::String("text".to_string()),
            SettingValue::Int(42),
            SettingValue::Float(1.5),
            SettingValue::Mode(Mode::Manual),
        ];

        for value in values {
            let json = serde_json::to_string(&value).unwrap();
            assert_eq!(serde_json::from_str::<SettingValue>(&json).unwrap(), value);
        }
    }

    #[test]
    fn node_manager_searches_definitions_and_creates_defaults() {
        let manager = NodeManager::default();
        assert_eq!(manager.search("command").len(), 1);

        let node = manager
            .create_node("delay-1", NodeKind::Delay, Position { x: 10.0, y: 20.0 })
            .unwrap();
        assert_eq!(node.id, "delay-1");
        assert_eq!(node.config["duration_ms"], 1000);

        let values = manager
            .find(NodeKind::Delay)
            .unwrap()
            .values_from_config(&node.config);
        assert_eq!(values.len(), 1);
        assert_eq!(values[0].value, SettingValue::Int(1000));
    }

    #[test]
    fn settings_round_trip_through_node_configuration() {
        let manager = NodeManager::default();

        let cases = [
            (
                NodeKind::Start,
                serde_json::json!({
                    "enabled": false,
                    "mode": "Cron",
                    "cron": "*/30 * * * * *",
                }),
            ),
            (
                NodeKind::Command,
                serde_json::json!({
                    "program": "python",
                    "args": ["-u", "script.py"],
                    "cwd": "C:\\flows",
                }),
            ),
            (NodeKind::Delay, serde_json::json!({ "duration_ms": 2500 })),
        ];

        for (kind, config) in cases {
            let values = manager.values(kind, &config).unwrap();
            let rewritten = manager.config_from_values(kind, &values).unwrap();

            match kind {
                NodeKind::Start => {
                    assert_eq!(rewritten["enabled"], config["enabled"]);
                    assert_eq!(rewritten["mode"], config["mode"]);
                    assert_eq!(rewritten["cron"], config["cron"]);
                }
                NodeKind::Command => {
                    assert_eq!(rewritten["program"], config["program"]);
                    assert_eq!(rewritten["args"], config["args"]);
                    assert_eq!(rewritten["cwd"], config["cwd"]);
                }
                NodeKind::Delay => {
                    assert_eq!(rewritten["duration_ms"], config["duration_ms"]);
                }
            }
        }
    }

    #[test]
    fn node_definitions_use_trigger_and_flow_categories() {
        fn assert_trigger<T: Trigger>(_: &T) {}
        fn assert_flow<T: FlowNode>(_: &T) {}

        let trigger = StartNode::default();
        assert_trigger(&trigger);
        assert_eq!(trigger.category(), NodeCategory::Trigger);
        assert!(trigger.settings().iter().any(|setting| {
            setting.key == "mode"
                && setting.value == SettingValue::Mode(Mode::Manual)
                && setting.description == "Choose manual execution or a CRON schedule"
        }));

        let command = CommandNode::default();
        let delay = DelayNode::default();
        assert_flow(&command);
        assert_flow(&delay);
        assert_eq!(command.category(), NodeCategory::Flow);
        assert_eq!(delay.kind(), NodeKind::Delay);
    }
}
