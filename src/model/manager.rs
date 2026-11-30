use serde_json::Value as JsonValue;

use super::{
    Node, NodeDefinition, NodeKind, NodeValue, Position,
    nodes::{CommandNode, DelayNode, StartNode},
};

pub struct NodeManager {
    definitions: Vec<Box<dyn NodeDefinition>>,
}

impl NodeManager {
    pub fn new() -> Self {
        Self {
            definitions: vec![
                Box::<StartNode>::default(),
                Box::<CommandNode>::default(),
                Box::<DelayNode>::default(),
            ],
        }
    }

    pub fn definitions(&self) -> Vec<&dyn NodeDefinition> {
        self.definitions
            .iter()
            .map(|definition| definition.as_ref())
            .collect()
    }

    pub fn register(&mut self, definition: impl NodeDefinition + 'static) {
        self.definitions.push(Box::new(definition));
    }

    pub fn search(&self, query: &str) -> Vec<&dyn NodeDefinition> {
        let query = query.trim().to_lowercase();
        self.definitions()
            .into_iter()
            .filter(|definition| {
                query.is_empty()
                    || definition.name().to_lowercase().contains(&query)
                    || definition.description().to_lowercase().contains(&query)
            })
            .collect()
    }

    pub fn find(&self, kind: NodeKind) -> Option<&dyn NodeDefinition> {
        self.definitions
            .iter()
            .find(|definition| definition.kind() == kind)
            .map(|definition| definition.as_ref())
    }

    pub fn create_node(
        &self,
        id: impl Into<String>,
        kind: NodeKind,
        position: Position,
    ) -> Option<Node> {
        let definition = self.find(kind)?;
        Some(Node {
            id: id.into(),
            kind,
            position,
            config: definition.default_config(),
        })
    }

    pub fn values(&self, kind: NodeKind, config: &JsonValue) -> Option<Vec<NodeValue>> {
        Some(self.find(kind)?.values_from_config(config))
    }

    pub fn config_from_values(&self, kind: NodeKind, values: &[NodeValue]) -> Option<JsonValue> {
        Some(self.find(kind)?.config_from_values(values))
    }
}

impl Default for NodeManager {
    fn default() -> Self {
        Self::new()
    }
}
