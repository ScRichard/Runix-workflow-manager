use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Value<T> {
    pub name: String,
    pub description: String,
    pub value: T,
}

impl<T> Value<T> {
    pub fn new(name: impl Into<String>, description: impl Into<String>, value: T) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            value,
        }
    }
}
