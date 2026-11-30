use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase")]
pub enum Mode {
    Manual,
    Cron,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModeValue {
    pub name: String,
    pub description: String,
    pub value: Mode,
    pub options: Vec<Mode>,
}

impl ModeValue {
    pub fn new(name: impl Into<String>, description: impl Into<String>, value: Mode) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            value,
            options: vec![Mode::Manual, Mode::Cron],
        }
    }

    pub fn with_options(mut self, options: Vec<Mode>) -> Self {
        self.options = options;
        self
    }
}

impl Default for ModeValue {
    fn default() -> Self {
        Self::new(
            "Mode",
            "Select how this workflow is triggered",
            Mode::Manual,
        )
    }
}
