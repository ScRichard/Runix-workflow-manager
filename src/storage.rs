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
    #[error(
        "unsupported workflow version {version} in {path}; this app supports version {supported}"
    )]
    UnsupportedVersion {
        path: PathBuf,
        version: u32,
        supported: u32,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct LoadedWorkflow {
    pub path: PathBuf,
    pub workflow: Workflow,
}

pub fn load_workflow(path: impl AsRef<Path>) -> Result<Workflow, StorageError> {
    let path = path.as_ref();
    let json = fs::read_to_string(path).map_err(|source| StorageError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let workflow: Workflow = serde_json::from_str(&json).map_err(|source| StorageError::Json {
        path: path.to_path_buf(),
        source,
    })?;
    if workflow.version != crate::model::WORKFLOW_VERSION {
        return Err(StorageError::UnsupportedVersion {
            path: path.to_path_buf(),
            version: workflow.version,
            supported: crate::model::WORKFLOW_VERSION,
        });
    }
    Ok(workflow)
}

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

pub fn scan_workflows(directory: impl AsRef<Path>) -> Result<Vec<LoadedWorkflow>, StorageError> {
    let directory = directory.as_ref();
    let entries = fs::read_dir(directory).map_err(|source| StorageError::Io {
        path: directory.to_path_buf(),
        source,
    })?;
    let mut workflows = Vec::new();

    for entry in entries {
        let entry = entry.map_err(|source| StorageError::Io {
            path: directory.to_path_buf(),
            source,
        })?;
        let path = entry.path();
        if !path.is_file()
            || !path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
        {
            continue;
        }

        match load_workflow(&path) {
            Ok(workflow) => workflows.push(LoadedWorkflow { path, workflow }),
            Err(error) => eprintln!("Skipping invalid workflow file: {error}"),
        }
    }

    workflows.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(workflows)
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
            version: crate::model::WORKFLOW_VERSION,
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

    #[test]
    fn scan_loads_json_and_skips_invalid_files() {
        let dir = tempfile::tempdir().unwrap();
        let valid = Workflow {
            id: "valid".to_string(),
            name: "Valid".to_string(),
            version: crate::model::WORKFLOW_VERSION,
            nodes: Vec::new(),
            edges: Vec::new(),
        };
        save_workflow(dir.path().join("valid.json"), &valid).unwrap();
        fs::write(dir.path().join("invalid.json"), "{not json").unwrap();
        fs::write(dir.path().join("ignore.txt"), "not a workflow").unwrap();

        let loaded = scan_workflows(dir.path()).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].workflow, valid);
        assert_eq!(loaded[0].path.file_name().unwrap(), "valid.json");
    }

    #[test]
    fn load_rejects_an_unsupported_workflow_version() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("future.json");
        fs::write(
            &path,
            r#"{"id":"future","name":"Future","version":2,"nodes":[],"edges":[]}"#,
        )
        .unwrap();

        assert!(matches!(
            load_workflow(&path),
            Err(StorageError::UnsupportedVersion { version: 2, .. })
        ));
    }
}
