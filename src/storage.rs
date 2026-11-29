use crate::model::Workflow;
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("I/O error for {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid workflow JSON in {path}: {source}")]
    Json {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
}

pub fn load_workflow(path: impl AsRef<Path>) -> Result<Workflow, StorageError> {
    let path = path.as_ref();
    let json = fs::read_to_string(path).map_err(|source| StorageError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    serde_json::from_str(&json).map_err(|source| StorageError::Json {
        path: path.to_path_buf(),
        source,
    })
}

#[allow(dead_code)]
pub fn save_workflow(path: impl AsRef<Path>, workflow: &Workflow) -> Result<(), StorageError> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|source| StorageError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let json = serde_json::to_string_pretty(workflow).map_err(|source| StorageError::Json {
        path: path.to_path_buf(),
        source,
    })?;
    fs::write(path, json).map_err(|source| StorageError::Io {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Node, NodeKind, Position};
    use serde_json::json;

    #[test]
    fn save_and_load_round_trip_in_temp_directory() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test-flow.json");
        let workflow = Workflow {
            id: "test".to_string(),
            name: "Test".to_string(),
            nodes: vec![Node {
                id: "hello".to_string(),
                kind: NodeKind::Command,
                position: Position { x: 10.0, y: 20.0 },
                config: json!({"program": "echo", "args": ["hello"]}),
            }],
            edges: Vec::new(),
        };

        save_workflow(&path, &workflow).unwrap();
        assert_eq!(load_workflow(&path).unwrap(), workflow);
    }
}
