mod executor;
pub mod model;
mod scheduler;
mod storage;

use slint::{Color, Model, SharedString, VecModel};
use slint_node_editor::{
    GraphLogic, LinkData, LinkPath, MovableNode, NodeEditorSetup, wire_node_editor, wire_selection,
};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

slint::include_modules!();

struct RunRequest {
    workflow: model::Workflow,
    start_node_id: String,
    cancelled: Arc<AtomicBool>,
}

fn node_id_from_pin(pin_id: i32) -> i32 {
    pin_id / 2
}

fn normalize_link_pins(first: i32, second: i32) -> Option<(i32, i32)> {
    match (first % 2, second % 2) {
        (1, 0) => Some((first, second)),
        (0, 1) => Some((second, first)),
        _ => None,
    }
}

impl MovableNode for NodeRow {
    fn id(&self) -> i32 {
        self.id
    }

    fn x(&self) -> f32 {
        self.x
    }

    fn y(&self) -> f32 {
        self.y
    }

    fn selected(&self) -> bool {
        self.selected
    }

    fn set_x(&mut self, x: f32) {
        self.x = x;
    }

    fn set_y(&mut self, y: f32) {
        self.y = y;
    }
}

#[allow(clippy::too_many_arguments)]
fn node_row(
    id: i32,
    x: f32,
    y: f32,
    title: &str,
    subtitle: &str,
    kind: &str,
    accent: Color,
    kind_key: &str,
    config: &str,
) -> NodeRow {
    let details = match kind_key {
        "StartCron" => format!("Enabled: true | CRON: {config}"),
        "StartManual" => "Enabled: true | Manual start".to_string(),
        "Command" => format!("Execute command: {config}"),
        "Delay" => format!("Wait {config} ms"),
        _ => String::new(),
    };
    NodeRow {
        id,
        x,
        y,
        selected: false,
        title: SharedString::from(title),
        subtitle: SharedString::from(subtitle),
        kind: SharedString::from(kind),
        accent,
        state: 0,
        kind_key: SharedString::from(kind_key),
        config: SharedString::from(config),
        program: SharedString::from(config.split_whitespace().next().unwrap_or("")),
        args: SharedString::from(
            config
                .split_whitespace()
                .skip(1)
                .collect::<Vec<_>>()
                .join(" "),
        ),
        cwd: SharedString::default(),
        enabled: true,
        details: SharedString::from(details),
        details_visible: false,
    }
}

fn node_kind_from_key(kind: &str) -> Option<model::NodeKind> {
    match kind {
        "Start" | "StartManual" | "StartCron" => Some(model::NodeKind::Start),
        "Command" => Some(model::NodeKind::Command),
        "Delay" => Some(model::NodeKind::Delay),
        _ => None,
    }
}

fn refresh_workflow_rows(
    workflows: &Rc<VecModel<WorkflowRow>>,
    active_path: Option<&Path>,
    unsaved_name: Option<&str>,
) -> Result<(), String> {
    let items = storage::scan_workflows("flows").map_err(|error| error.to_string())?;
    workflows.clear();
    for item in items {
        let path = item.path.to_string_lossy().into_owned();
        workflows.push(WorkflowRow {
            name: SharedString::from(item.workflow.name),
            active: active_path.is_some_and(|active| active == item.path.as_path()),
            path: SharedString::from(path),
        });
    }
    if let Some(name) = unsaved_name {
        workflows.push(WorkflowRow {
            name: SharedString::from(format!("{name} (unsaved)")),
            path: SharedString::default(),
            active: true,
        });
    }
    Ok(())
}

fn catalog_rows(manager: &model::NodeManager, query: &str) -> Vec<CatalogRow> {
    manager
        .search(query)
        .into_iter()
        .map(|definition| {
            let (kind, category, accent) = match definition.kind() {
                model::NodeKind::Start => ("Start", "TRIGGER", Color::from_rgb_u8(106, 197, 232)),
                model::NodeKind::Command => {
                    ("Command", "FLOW NODE", Color::from_rgb_u8(115, 189, 115))
                }
                model::NodeKind::Delay => ("Delay", "FLOW NODE", Color::from_rgb_u8(217, 154, 89)),
            };
            CatalogRow {
                kind: SharedString::from(kind),
                name: SharedString::from(definition.name()),
                description: SharedString::from(definition.description()),
                category: SharedString::from(category),
                accent,
            }
        })
        .collect()
}

fn settings_for_node(manager: &model::NodeManager, row: &NodeRow) -> Vec<ValueRow> {
    let Some(kind) = node_kind_from_key(row.kind_key.as_str()) else {
        return Vec::new();
    };
    let config = match kind {
        model::NodeKind::Start => serde_json::json!({
            "enabled": row.enabled,
            "mode": if row.kind_key.as_str() == "StartCron" { "Cron" } else { "Manual" },
            "cron": row.config.as_str(),
        }),
        model::NodeKind::Command => serde_json::json!({
            "program": row.program.as_str(),
            "args": row.args.split_whitespace().collect::<Vec<_>>(),
            "cwd": (!row.cwd.is_empty()).then_some(row.cwd.as_str()),
        }),
        model::NodeKind::Delay => serde_json::json!({
            "duration_ms": row.config.parse::<u64>().unwrap_or(1000),
        }),
    };
    manager
        .values(kind, &config)
        .unwrap_or_default()
        .into_iter()
        .map(|setting| {
            let (kind, value, description, options) = match setting.value {
                model::SettingValue::Boolean(value) => (
                    "boolean",
                    value.value.to_string(),
                    value.description,
                    Vec::<SharedString>::new(),
                ),
                model::SettingValue::String(value) => (
                    "string",
                    value.value,
                    value.description,
                    Vec::<SharedString>::new(),
                ),
                model::SettingValue::Int(value) => (
                    "int",
                    value.value.to_string(),
                    value.description,
                    Vec::<SharedString>::new(),
                ),
                model::SettingValue::Float(value) => (
                    "float",
                    value.value.to_string(),
                    value.description,
                    Vec::<SharedString>::new(),
                ),
                model::SettingValue::Mode(value) => (
                    "mode",
                    match value.value {
                        model::value::Mode::Manual => "Manual".to_string(),
                        model::value::Mode::Cron => "Cron".to_string(),
                    },
                    value.description,
                    value
                        .options
                        .into_iter()
                        .map(|option| {
                            SharedString::from(match option {
                                model::value::Mode::Manual => "Manual",
                                model::value::Mode::Cron => "Cron",
                            })
                        })
                        .collect(),
                ),
            };
            ValueRow {
                key: SharedString::from(setting.key),
                name: SharedString::from(setting.label),
                description: SharedString::from(description),
                kind: SharedString::from(kind),
                value: SharedString::from(value),
                options: Rc::new(VecModel::from(options)).into(),
            }
        })
        .collect()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let scheduler = Rc::new(RefCell::new(scheduler::Scheduler::new()));
    let node_manager = Rc::new(model::NodeManager::new());

    let window = MainWindow::new()?;
    window.set_workflow_name(SharedString::from("Untitled Flow"));
    let catalog = Rc::new(VecModel::<CatalogRow>::from(catalog_rows(
        &node_manager,
        "",
    )));
    let edit_values = Rc::new(VecModel::<ValueRow>::from(Vec::new()));
    window.set_catalog(catalog.clone().into());
    window.set_edit_values(edit_values.clone().into());
    window.on_search_nodes({
        let catalog = catalog.clone();
        let node_manager = node_manager.clone();
        move |query| {
            catalog.clear();
            for item in catalog_rows(&node_manager, query.as_str()) {
                catalog.push(item);
            }
        }
    });

    let nodes = Rc::new(VecModel::<NodeRow>::from(vec![
        node_row(
            1,
            80.0,
            180.0,
            "Start",
            "Manual start (enabled)",
            "TRIGGER",
            Color::from_rgb_u8(106, 197, 232),
            "StartManual",
            "",
        ),
        node_row(
            2,
            330.0,
            180.0,
            "Command",
            "cmd /C echo hello",
            "COMMAND",
            Color::from_rgb_u8(115, 189, 115),
            "Command",
            "cmd /C echo hello",
        ),
        node_row(
            3,
            580.0,
            180.0,
            "Delay",
            "Wait 1 second",
            "DELAY",
            Color::from_rgb_u8(217, 154, 89),
            "Delay",
            "1000",
        ),
    ]));

    let links = Rc::new(VecModel::<LinkData>::from(vec![
        LinkData {
            id: 1,
            start_pin_id: 3,
            end_pin_id: 4,
            color: Color::from_rgb_u8(106, 197, 232),
            selected: false,
            line_width: 2.5,
            status: -1,
            accent: 0,
            dimmed: false,
        },
        LinkData {
            id: 2,
            start_pin_id: 5,
            end_pin_id: 6,
            color: Color::from_rgb_u8(115, 189, 115),
            selected: false,
            line_width: 2.5,
            status: -1,
            accent: 0,
            dimmed: false,
        },
    ]));

    let current_path = Rc::new(RefCell::new(None::<PathBuf>));
    let workflows = Rc::new(VecModel::<WorkflowRow>::from(Vec::new()));
    let discovered = storage::scan_workflows("flows")?;
    if let Some(loaded) = discovered.into_iter().next() {
        let (loaded_nodes, loaded_links) = load_designer_workflow(&loaded.path)?;
        let workflow = storage::load_workflow(&loaded.path)?;
        nodes.clear();
        for row in loaded_nodes {
            nodes.push(row);
        }
        links.clear();
        for link in loaded_links {
            links.push(link);
        }
        window.set_workflow_name(SharedString::from(workflow.name));
        *current_path.borrow_mut() = Some(loaded.path);
    }
    let active_path = current_path.borrow().clone();
    let unsaved_name = active_path.is_none().then(|| window.get_workflow_name());
    refresh_workflow_rows(&workflows, active_path.as_deref(), unsaved_name.as_deref())?;

    let logs = Rc::new(VecModel::<LogRow>::from(vec![
        LogRow {
            time: SharedString::from("now"),
            level: SharedString::from("INFO"),
            message: SharedString::from("Workflow editor ready"),
        },
        LogRow {
            time: SharedString::from("now"),
            level: SharedString::from("INFO"),
            message: SharedString::from("Select Run flow to execute the active flow"),
        },
    ]));

    window.set_nodes(nodes.clone().into());
    window.set_links(links.clone().into());
    window.set_logs(logs.clone().into());
    window.set_workflows(workflows.clone().into());
    window.set_is_dirty(false);
    if let Err(error) = refresh_cron_schedule(&scheduler, &nodes, window.as_weak()) {
        logs.push(LogRow {
            time: SharedString::from("now"),
            level: SharedString::from("ERROR"),
            message: SharedString::from(format!("CRON schedule error: {error}")),
        });
        window.set_status(SharedString::from(format!("CRON schedule error: {error}")));
    }

    let is_dirty = Rc::new(Cell::new(false));
    let setup = NodeEditorSetup::new({
        let nodes = nodes.clone();
        let is_dirty = is_dirty.clone();
        let window_handle = window.as_weak();
        move |node_id, dx, dy| {
            GraphLogic::commit_drag(&nodes, node_id, dx, dy);
            is_dirty.set(true);
            if let Some(window) = window_handle.upgrade() {
                window.set_is_dirty(true);
                window.set_status(SharedString::from("Unsaved changes"));
            }
        }
    });

    wire_node_editor!(window, setup);
    wire_selection!(window, setup, nodes, links);

    window.on_metadata_changed({
        let is_dirty = is_dirty.clone();
        let window_handle = window.as_weak();
        move |_| {
            is_dirty.set(true);
            if let Some(window) = window_handle.upgrade() {
                window.set_is_dirty(true);
                window.set_status(SharedString::from("Unsaved changes"));
            }
        }
    });

    let (run_sender, run_receiver) = mpsc::channel::<RunRequest>();
    let worker_window = window.as_weak();
    thread::spawn(move || {
        while let Ok(request) = run_receiver.recv() {
            let weak = worker_window.clone();
            let result = executor::execute_workflow(
                &request.workflow,
                &request.start_node_id,
                &request.cancelled,
                |event| {
                    let weak = weak.clone();
                    let (node_id, state, message, output) = match event {
                        executor::NodeState::Running(id) => (
                            id.parse().unwrap_or_default(),
                            1,
                            "Running".to_string(),
                            String::new(),
                        ),
                        executor::NodeState::Success(id, output) => {
                            let details = format!(
                                "exit={:?}; stdout={}; stderr={}",
                                output.exit_code,
                                output.stdout.trim(),
                                output.stderr.trim()
                            );
                            (
                                id.parse().unwrap_or_default(),
                                2,
                                "Succeeded".to_string(),
                                details,
                            )
                        }
                        executor::NodeState::Failed(id, message) => {
                            (id.parse().unwrap_or_default(), 3, message, String::new())
                        }
                        executor::NodeState::Warning(message) => (0, 0, message, String::new()),
                        executor::NodeState::Cancelled => {
                            (0, 4, "Execution stopped".to_string(), String::new())
                        }
                        executor::NodeState::Completed => {
                            (0, 5, "Flow completed".to_string(), String::new())
                        }
                    };
                    if let Err(error) = slint::invoke_from_event_loop(move || {
                        if let Some(window) = weak.upgrade() {
                            window.invoke_executor_event(
                                node_id,
                                state,
                                SharedString::from(message),
                                SharedString::from(output),
                            );
                        }
                    }) {
                        eprintln!("Could not deliver executor update to UI: {error}");
                    }
                },
            );
            if let Err(error) = result {
                eprintln!("Workflow execution ended: {error}");
            }
        }
    });

    let controller = setup.controller().clone();
    window
        .global::<NodeEditorComputations>()
        .on_compute_link_path(move |start_pin_id, end_pin_id, _version| {
            let cache = controller.cache();
            let cache = cache.borrow();
            let Some((start_x, start_y, end_x, end_y)) =
                cache.resolve_link_endpoints_world(start_pin_id, end_pin_id)
            else {
                return LinkPath::default();
            };

            let x = start_x.min(end_x);
            let y = start_y.min(end_y);
            let width = (end_x - start_x).abs().max(0.1);
            let height = (end_y - start_y).abs().max(0.1);
            LinkPath {
                commands: format!(
                    "M {} {} L {} {}",
                    start_x - x,
                    start_y - y,
                    end_x - x,
                    end_y - y
                )
                .into(),
                x,
                y,
                width,
                height,
            }
        });

    window.on_open_node_editor({
        let nodes = nodes.clone();
        let node_manager = node_manager.clone();
        let edit_values = edit_values.clone();
        let window_handle = window.as_weak();
        move |node_id| {
            if let Some(window) = window_handle.upgrade() {
                for index in 0..nodes.row_count() {
                    if let Some(mut row) = nodes.row_data(index)
                        && row.id == node_id
                    {
                        row.selected = true;
                        nodes.set_row_data(index, row.clone());
                        window.set_editing_node_id(node_id);
                        window.set_edit_title(row.title.clone());
                        window.set_edit_config(row.config.clone());
                        window.set_edit_program(row.program.clone());
                        window.set_edit_args(row.args.clone());
                        window.set_edit_cwd(row.cwd.clone());
                        window.set_edit_kind(row.kind_key.clone());
                        window.set_edit_enabled(row.enabled);
                        edit_values.clear();
                        for value in settings_for_node(&node_manager, &row) {
                            edit_values.push(value);
                        }
                        window.set_edit_values(edit_values.clone().into());
                        window.set_editor_visible(true);
                        window.set_editor_open(true);
                        break;
                    }
                }
            }
        }
    });

    window.on_setting_changed({
        let edit_values = edit_values.clone();
        let window_handle = window.as_weak();
        move |key, value| {
            if let Some(window) = window_handle.upgrade() {
                match key.as_str() {
                    "enabled" => window.set_edit_enabled(value == "true"),
                    "mode" if value == "Cron" => {
                        window.set_edit_kind(SharedString::from("StartCron"));
                        if window.get_edit_config().is_empty() {
                            window.set_edit_config(SharedString::from("0 */5 * * * *"));
                        }
                    }
                    "mode" => {
                        window.set_edit_kind(SharedString::from("StartManual"));
                        window.set_edit_config(SharedString::default());
                    }
                    "cron" | "duration_ms" => window.set_edit_config(value.clone()),
                    "program" => window.set_edit_program(value.clone()),
                    "args" => window.set_edit_args(value.clone()),
                    "cwd" => window.set_edit_cwd(value.clone()),
                    _ => {}
                }
                for index in 0..edit_values.row_count() {
                    if let Some(mut setting) = edit_values.row_data(index)
                        && setting.key == key
                    {
                        setting.value = value.clone();
                        edit_values.set_row_data(index, setting);
                        break;
                    }
                }
            }
        }
    });

    window.on_close_node_editor({
        let window_handle = window.as_weak();
        move || {
            if let Some(window) = window_handle.upgrade() {
                window.set_editor_visible(false);
                window.set_editor_open(false);
            }
        }
    });

    window.on_save_node({
        let nodes = nodes.clone();
        let is_dirty = is_dirty.clone();
        let scheduler = scheduler.clone();
        let logs = logs.clone();
        let window_handle = window.as_weak();
        move |node_id, title, config, enabled, editor_kind, program, args, cwd| {
            for index in 0..nodes.row_count() {
                if let Some(mut row) = nodes.row_data(index)
                    && row.id == node_id
                {
                    row.title = title.clone();
                    row.config = config.clone();
                    row.program = program.clone();
                    row.args = args.clone();
                    row.cwd = cwd.clone();
                    row.kind_key = editor_kind.clone();
                    row.enabled = enabled;
                    row.accent = if row.kind_key.as_str() == "StartCron" {
                        Color::from_rgb_u8(239, 199, 94)
                    } else if row.kind_key.as_str() == "StartManual" {
                        Color::from_rgb_u8(106, 197, 232)
                    } else {
                        row.accent
                    };
                    row.subtitle = match row.kind_key.as_str() {
                        "StartCron" => SharedString::from(format!("CRON: {config}")),
                        "StartManual" => SharedString::from(if enabled {
                            "Manual start (enabled)"
                        } else {
                            "Manual start (disabled)"
                        }),
                        "Command" => SharedString::from(format!("Run: {program} {}", args.trim())),
                        "Delay" => SharedString::from(format!("Wait: {config} ms")),
                        _ => SharedString::from("Configured"),
                    };
                    row.details = SharedString::from(match row.kind_key.as_str() {
                        "StartCron" => format!("Enabled: {enabled} | CRON: {config}"),
                        "StartManual" => format!("Enabled: {enabled} | Manual start"),
                        "Command" => format!(
                            "Execute {} {}{}",
                            program,
                            args,
                            if cwd.is_empty() {
                                String::new()
                            } else {
                                format!(" in {cwd}")
                            }
                        ),
                        "Delay" => format!("Wait {config} ms"),
                        _ => String::new(),
                    });
                    nodes.set_row_data(index, row);
                    break;
                }
            }
            is_dirty.set(true);
            if let Some(window) = window_handle.upgrade() {
                let schedule_error =
                    refresh_cron_schedule(&scheduler, &nodes, window.as_weak()).err();
                window.set_is_dirty(true);
                if let Some(error) = schedule_error {
                    logs.push(LogRow {
                        time: SharedString::from("now"),
                        level: SharedString::from("ERROR"),
                        message: SharedString::from(format!("CRON schedule error: {error}")),
                    });
                    window.set_status(SharedString::from(format!("CRON schedule error: {error}")));
                } else {
                    window.set_status(SharedString::from("Unsaved changes"));
                }
                window.set_editor_visible(false);
                window.set_editor_open(false);
            }
        }
    });

    window.on_toggle_node_summary({
        let nodes = nodes.clone();
        move |node_id| {
            for index in 0..nodes.row_count() {
                if let Some(mut row) = nodes.row_data(index)
                    && row.id == node_id
                {
                    row.details_visible = !row.details_visible;
                    nodes.set_row_data(index, row);
                    break;
                }
            }
        }
    });

    window.on_open_selected_node({
        let nodes = nodes.clone();
        let window_handle = window.as_weak();
        move || {
            let selected = (0..nodes.row_count())
                .filter_map(|index| nodes.row_data(index))
                .find(|row| row.selected)
                .map(|row| row.id);
            if let Some(node_id) = selected
                && let Some(window) = window_handle.upgrade()
            {
                window.invoke_open_node_editor(node_id);
            }
        }
    });

    let pending_action = Rc::new(RefCell::new(None::<String>));
    window.on_menu_action({
        let nodes = nodes.clone();
        let links = links.clone();
        let logs = logs.clone();
        let current_path = current_path.clone();
        let workflows = workflows.clone();
        let is_dirty = is_dirty.clone();
        let pending_action = pending_action.clone();
        let scheduler = scheduler.clone();
        let window_handle = window.as_weak();
        move |action| {
            let Some(window) = window_handle.upgrade() else {
                return;
            };
            if (action == "open"
                || action == "create"
                || action == "reload"
                || action.as_str().starts_with("switch:"))
                && is_dirty.get()
            {
                *pending_action.borrow_mut() = Some(action.to_string());
                window.set_unsaved_dialog_visible(true);
                window.set_status(SharedString::from("Unsaved changes"));
                return;
            }
            match action.as_str() {
                "resolve-cancel" => {
                    *pending_action.borrow_mut() = None;
                    window.set_unsaved_dialog_visible(false);
                    return;
                }
                "resolve-discard" => {
                    is_dirty.set(false);
                    window.set_is_dirty(false);
                    window.set_unsaved_dialog_visible(false);
                    if let Some(next_action) = pending_action.borrow_mut().take() {
                        window.invoke_menu_action(SharedString::from(next_action));
                    }
                    return;
                }
                "resolve-save" => {
                    let existing_path = current_path.borrow().clone();
                    match save_current_flow(
                        &nodes,
                        &links,
                        existing_path.as_deref(),
                        window.get_workflow_name().as_str(),
                    ) {
                        Ok(Some(saved_path)) => {
                            *current_path.borrow_mut() = Some(saved_path);
                            let active_path = current_path.borrow().clone();
                            if let Err(error) =
                                refresh_workflow_rows(&workflows, active_path.as_deref(), None)
                            {
                                window.set_status(SharedString::from(format!(
                                    "Saved; flow list refresh failed: {error}"
                                )));
                            }
                            is_dirty.set(false);
                            window.set_is_dirty(false);
                            window.set_unsaved_dialog_visible(false);
                            if let Some(next_action) = pending_action.borrow_mut().take() {
                                window.invoke_menu_action(SharedString::from(next_action));
                            }
                        }
                        Ok(None) => {
                            window.set_status(SharedString::from("Save cancelled"));
                        }
                        Err(error) => {
                            window.set_status(SharedString::from(format!("Save failed: {error}")));
                            logs.push(LogRow {
                                time: SharedString::from("now"),
                                level: SharedString::from("ERROR"),
                                message: SharedString::from(format!(
                                    "Could not save flow: {error}"
                                )),
                            });
                        }
                    }
                    return;
                }
                _ => {}
            }
            if let Some(path) = action.as_str().strip_prefix("switch:") {
                let path = PathBuf::from(path);
                let result =
                    load_designer_workflow(&path).and_then(|(loaded_nodes, loaded_links)| {
                        storage::load_workflow(&path)
                            .map(|workflow| (loaded_nodes, loaded_links, workflow))
                            .map_err(|error| error.to_string())
                    });
                match result {
                    Ok((loaded_nodes, loaded_links, workflow)) => {
                        nodes.clear();
                        for row in loaded_nodes {
                            nodes.push(row);
                        }
                        links.clear();
                        for link in loaded_links {
                            links.push(link);
                        }
                        *current_path.borrow_mut() = Some(path.clone());
                        window.set_workflow_name(SharedString::from(workflow.name));
                        is_dirty.set(false);
                        window.set_is_dirty(false);
                        if let Err(error) = refresh_workflow_rows(&workflows, Some(&path), None) {
                            logs.push(LogRow {
                                time: SharedString::from("now"),
                                level: SharedString::from("ERROR"),
                                message: SharedString::from(format!(
                                    "Flow list refresh failed: {error}"
                                )),
                            });
                        }
                        match refresh_cron_schedule(&scheduler, &nodes, window.as_weak()) {
                            Ok(()) => window.set_status(SharedString::from(format!(
                                "Opened {}",
                                path.file_name()
                                    .and_then(|name| name.to_str())
                                    .unwrap_or("workflow.json")
                            ))),
                            Err(error) => window.set_status(SharedString::from(format!(
                                "CRON schedule error: {error}"
                            ))),
                        }
                    }
                    Err(error) => {
                        logs.push(LogRow {
                            time: SharedString::from("now"),
                            level: SharedString::from("ERROR"),
                            message: SharedString::from(format!("Flow switch failed: {error}")),
                        });
                        window
                            .set_status(SharedString::from(format!("Flow switch failed: {error}")));
                    }
                }
                return;
            }
            match action.as_str() {
                "open" => {
                    if let Some(path) = pick_workflow_file() {
                        match load_designer_workflow(&path) {
                            Ok((loaded_nodes, loaded_links)) => {
                                match storage::load_workflow(&path) {
                                    Ok(workflow) => {
                                        nodes.clear();
                                        for row in loaded_nodes {
                                            nodes.push(row);
                                        }
                                        links.clear();
                                        for link in loaded_links {
                                            links.push(link);
                                        }
                                        *current_path.borrow_mut() = Some(path.clone());
                                        window.set_workflow_name(SharedString::from(workflow.name));
                                        if let Err(error) =
                                            refresh_workflow_rows(&workflows, Some(&path), None)
                                        {
                                            logs.push(LogRow {
                                                time: SharedString::from("now"),
                                                level: SharedString::from("ERROR"),
                                                message: SharedString::from(format!(
                                                    "Flow list refresh failed: {error}"
                                                )),
                                            });
                                        }
                                        is_dirty.set(false);
                                        window.set_is_dirty(false);
                                        match refresh_cron_schedule(
                                            &scheduler,
                                            &nodes,
                                            window.as_weak(),
                                        ) {
                                            Ok(()) => {
                                                window.set_status(SharedString::from(format!(
                                                    "Opened {} (format v{})",
                                                    path.file_name()
                                                        .and_then(|name| name.to_str())
                                                        .unwrap_or("workflow.json"),
                                                    workflow.version
                                                )))
                                            }
                                            Err(error) => {
                                                logs.push(LogRow {
                                                    time: SharedString::from("now"),
                                                    level: SharedString::from("ERROR"),
                                                    message: SharedString::from(format!(
                                                        "CRON schedule error: {error}"
                                                    )),
                                                });
                                                window.set_status(SharedString::from(format!(
                                                    "CRON schedule error: {error}"
                                                )));
                                            }
                                        }
                                    }
                                    Err(error) => {
                                        report_open_error(&window, &logs, error.to_string());
                                    }
                                }
                            }
                            Err(error) => report_open_error(&window, &logs, error),
                        }
                    } else {
                        window.set_status(SharedString::from("Open cancelled"));
                    }
                }
                "create" => {
                    nodes.clear();
                    links.clear();
                    *current_path.borrow_mut() = None;
                    nodes.push(node_row(
                        1,
                        80.0,
                        180.0,
                        "Start",
                        "Manual start (enabled)",
                        "START",
                        Color::from_rgb_u8(106, 197, 232),
                        "StartManual",
                        "",
                    ));
                    window.set_workflow_name(SharedString::from("Untitled Flow"));
                    if let Err(error) =
                        refresh_workflow_rows(&workflows, None, Some("Untitled Flow"))
                    {
                        logs.push(LogRow {
                            time: SharedString::from("now"),
                            level: SharedString::from("ERROR"),
                            message: SharedString::from(format!(
                                "Flow list refresh failed: {error}"
                            )),
                        });
                    }
                    scheduler.borrow_mut().clear();
                    is_dirty.set(true);
                    window.set_is_dirty(true);
                    window.set_status(SharedString::from("New flow created"));
                }
                "save" => {
                    let existing_path = current_path.borrow().clone();
                    match save_current_flow(
                        &nodes,
                        &links,
                        existing_path.as_deref(),
                        window.get_workflow_name().as_str(),
                    ) {
                        Ok(Some(saved_path)) => {
                            *current_path.borrow_mut() = Some(saved_path);
                            let active_path = current_path.borrow().clone();
                            if let Err(error) =
                                refresh_workflow_rows(&workflows, active_path.as_deref(), None)
                            {
                                logs.push(LogRow {
                                    time: SharedString::from("now"),
                                    level: SharedString::from("ERROR"),
                                    message: SharedString::from(format!(
                                        "Flow list refresh failed: {error}"
                                    )),
                                });
                            }
                            is_dirty.set(false);
                            window.set_is_dirty(false);
                            window.set_status(SharedString::from("Flow saved"));
                        }
                        Ok(None) => window.set_status(SharedString::from("Save cancelled")),
                        Err(error) => {
                            window.set_status(SharedString::from(format!("Save failed: {error}")));
                            logs.push(LogRow {
                                time: SharedString::from("now"),
                                level: SharedString::from("ERROR"),
                                message: SharedString::from(format!(
                                    "Could not save flow: {error}"
                                )),
                            });
                        }
                    }
                }
                "reload" => {
                    window.invoke_reload_flows();
                }
                "information" => {
                    window.set_status(SharedString::from(
                        "Runix: local workflow editor; one Start node per flow",
                    ));
                    logs.push(LogRow {
                        time: SharedString::from("now"),
                        level: SharedString::from("INFO"),
                        message: SharedString::from(
                            "Runix supports one Start node plus Command and Delay nodes",
                        ),
                    });
                }
                "settings" => {
                    window.set_status(SharedString::from("No additional preferences available"));
                }
                "help" => {
                    window.set_status(SharedString::from(
                        "Add nodes from the palette, connect pins, right-click to edit",
                    ));
                }
                _ => {
                    window.set_status(SharedString::from("Unknown menu action"));
                }
            }
        }
    });

    window.on_reload_flows({
        let nodes = nodes.clone();
        let links = links.clone();
        let logs = logs.clone();
        let current_path = current_path.clone();
        let workflows = workflows.clone();
        let is_dirty = is_dirty.clone();
        let pending_action = pending_action.clone();
        let scheduler = scheduler.clone();
        let window_handle = window.as_weak();
        move || {
            if is_dirty.get() {
                *pending_action.borrow_mut() = Some("reload".to_string());
                if let Some(window) = window_handle.upgrade() {
                    window.set_unsaved_dialog_visible(true);
                }
                return;
            }
            let result = storage::scan_workflows("flows")
                .map_err(|error| error.to_string())
                .and_then(|items| {
                    if items.is_empty() {
                        return Err("no valid workflow JSON files found in flows/".to_string());
                    }
                    let preferred = current_path.borrow().clone();
                    let selected = preferred
                        .as_ref()
                        .and_then(|path| items.iter().find(|item| item.path == *path))
                        .or_else(|| items.first())
                        .expect("items checked as non-empty");
                    load_designer_workflow(&selected.path).and_then(
                        |(loaded_nodes, loaded_links)| {
                            storage::load_workflow(&selected.path)
                                .map(|workflow| {
                                    (selected.path.clone(), loaded_nodes, loaded_links, workflow)
                                })
                                .map_err(|error| error.to_string())
                        },
                    )
                });
            match result {
                Ok((path, loaded_nodes, loaded_links, workflow)) => {
                    nodes.clear();
                    for row in loaded_nodes {
                        nodes.push(row);
                    }
                    links.clear();
                    for link in loaded_links {
                        links.push(link);
                    }
                    *current_path.borrow_mut() = Some(path.clone());
                    if let Err(error) = refresh_workflow_rows(&workflows, Some(&path), None) {
                        logs.push(LogRow {
                            time: SharedString::from("now"),
                            level: SharedString::from("ERROR"),
                            message: SharedString::from(format!(
                                "Flow list refresh failed: {error}"
                            )),
                        });
                    }
                    let schedule_error = if let Some(window) = window_handle.upgrade() {
                        window.set_workflow_name(SharedString::from(workflow.name));
                        refresh_cron_schedule(&scheduler, &nodes, window.as_weak()).err()
                    } else {
                        None
                    };
                    if let Some(error) = schedule_error.as_ref() {
                        logs.push(LogRow {
                            time: SharedString::from("now"),
                            level: SharedString::from("ERROR"),
                            message: SharedString::from(format!("CRON schedule error: {error}")),
                        });
                        if let Some(window) = window_handle.upgrade() {
                            window.set_status(SharedString::from(format!(
                                "CRON schedule error: {error}"
                            )));
                        }
                    }
                    is_dirty.set(false);
                    if let Some(window) = window_handle.upgrade() {
                        window.set_is_dirty(false);
                        if schedule_error.is_none() {
                            window.set_status(SharedString::from("Flows reloaded"));
                        }
                    }
                }
                Err(error) => {
                    logs.push(LogRow {
                        time: SharedString::from("now"),
                        level: SharedString::from("ERROR"),
                        message: SharedString::from(format!("Reload failed: {error}")),
                    });
                    if let Some(window) = window_handle.upgrade() {
                        window.set_status(SharedString::from(format!("Reload failed: {error}")));
                    }
                }
            }
        }
    });

    window.on_select_workflow({
        let window_handle = window.as_weak();
        move |path| {
            if !path.is_empty()
                && let Some(window) = window_handle.upgrade()
            {
                window.invoke_menu_action(SharedString::from(format!("switch:{path}")));
            }
        }
    });

    window.on_create_workflow({
        let window_handle = window.as_weak();
        move || {
            if let Some(window) = window_handle.upgrade() {
                window.invoke_menu_action(SharedString::from("create"));
            }
        }
    });

    window.on_refresh_workflows({
        let window_handle = window.as_weak();
        move || {
            if let Some(window) = window_handle.upgrade() {
                window.invoke_reload_flows();
            }
        }
    });

    window.on_link_requested({
        let nodes = nodes.clone();
        let links = links.clone();
        let logs = logs.clone();
        let is_dirty = is_dirty.clone();
        let window_handle = window.as_weak();
        move |start_pin, end_pin| {
            let Some((start_output, end_input)) = normalize_link_pins(start_pin, end_pin) else {
                logs.push(LogRow {
                    time: SharedString::from("now"),
                    level: SharedString::from("WARN"),
                    message: SharedString::from(
                        "Connection requires one output pin and one input pin",
                    ),
                });
                return;
            };
            if node_id_from_pin(start_output) == node_id_from_pin(end_input) {
                logs.push(LogRow {
                    time: SharedString::from("now"),
                    level: SharedString::from("WARN"),
                    message: SharedString::from("A node cannot be connected to itself"),
                });
                return;
            }
            let target_id = end_input / 2;
            if (0..nodes.row_count())
                .filter_map(|index| nodes.row_data(index))
                .any(|row| row.id == target_id && row.kind_key.as_str().starts_with("Start"))
            {
                logs.push(LogRow {
                    time: SharedString::from("now"),
                    level: SharedString::from("ERROR"),
                    message: SharedString::from("The Start node cannot have incoming connections"),
                });
                return;
            }

            let duplicate = (0..links.row_count())
                .filter_map(|index| links.row_data(index))
                .any(|link| link.start_pin_id == start_output && link.end_pin_id == end_input);
            if !duplicate {
                let id = links.row_count() as i32 + 1;
                links.push(LinkData {
                    id,
                    start_pin_id: start_output,
                    end_pin_id: end_input,
                    color: Color::from_rgb_u8(106, 197, 232),
                    selected: false,
                    line_width: 2.5,
                    status: -1,
                    accent: 0,
                    dimmed: false,
                });
                logs.push(LogRow {
                    time: SharedString::from("now"),
                    level: SharedString::from("INFO"),
                    message: SharedString::from("Flow connection added"),
                });
                if let Some(window) = window_handle.upgrade() {
                    is_dirty.set(true);
                    window.set_is_dirty(true);
                    window.set_status(SharedString::from("Unsaved changes"));
                }
            }
        }
    });

    window.on_add_node({
        let nodes = nodes.clone();
        let logs = logs.clone();
        let is_dirty = is_dirty.clone();
        let node_manager = node_manager.clone();
        let window_handle = window.as_weak();
        move |kind| {
            if kind.as_str() == "Start"
                && (0..nodes.row_count())
                    .filter_map(|index| nodes.row_data(index))
                    .any(|row| row.kind_key.as_str().starts_with("Start"))
            {
                logs.push(LogRow {
                    time: SharedString::from("now"),
                    level: SharedString::from("ERROR"),
                    message: SharedString::from("A flow can contain exactly one Start node"),
                });
                if let Some(window) = window_handle.upgrade() {
                    window.set_status(SharedString::from("Flow already has a Start node"));
                }
                return;
            }

            let next_id = (0..nodes.row_count())
                .filter_map(|index| nodes.row_data(index))
                .map(|row| row.id)
                .max()
                .unwrap_or(0)
                + 1;
            let offset = (nodes.row_count() as f32) * 28.0;
            let Some(node_kind) = node_kind_from_key(kind.as_str()) else {
                return;
            };
            let position = model::Position {
                x: 220.0 + offset,
                y: 300.0 + offset / 3.0,
            };
            let Some(created) = node_manager.create_node(next_id.to_string(), node_kind, position)
            else {
                return;
            };
            let Some(definition) = node_manager.find(node_kind) else {
                return;
            };
            let (title, subtitle, kind_label, accent, kind_key, default_config) = match node_kind {
                model::NodeKind::Start => (
                    "Start",
                    "Manual start (enabled)".to_string(),
                    "TRIGGER",
                    Color::from_rgb_u8(106, 197, 232),
                    "StartManual",
                    String::new(),
                ),
                model::NodeKind::Command => (
                    definition.name(),
                    "Configure command".to_string(),
                    "COMMAND",
                    Color::from_rgb_u8(115, 189, 115),
                    "Command",
                    String::new(),
                ),
                model::NodeKind::Delay => (
                    definition.name(),
                    "Wait for duration".to_string(),
                    "DELAY",
                    Color::from_rgb_u8(217, 154, 89),
                    "Delay",
                    created
                        .config
                        .get("duration_ms")
                        .and_then(serde_json::Value::as_u64)
                        .unwrap_or(1000)
                        .to_string(),
                ),
            };

            nodes.push(node_row(
                next_id,
                created.position.x,
                created.position.y,
                title,
                &subtitle,
                kind_label,
                accent,
                kind_key,
                &default_config,
            ));
            logs.push(LogRow {
                time: SharedString::from("now"),
                level: SharedString::from("INFO"),
                message: SharedString::from(format!("Added {title} node")),
            });

            if let Some(window) = window_handle.upgrade() {
                is_dirty.set(true);
                window.set_is_dirty(true);
                window.set_status(SharedString::from("Unsaved changes"));
            }
        }
    });

    window.on_delete_node({
        let nodes = nodes.clone();
        let links = links.clone();
        let logs = logs.clone();
        let is_dirty = is_dirty.clone();
        let window_handle = window.as_weak();
        move |node_id| {
            if let Some(row) = (0..nodes.row_count())
                .filter_map(|index| nodes.row_data(index))
                .find(|row| row.id == node_id)
                && row.kind_key.as_str().starts_with("Start")
            {
                logs.push(LogRow {
                    time: SharedString::from("now"),
                    level: SharedString::from("ERROR"),
                    message: SharedString::from("A flow must keep exactly one Start node"),
                });
                if let Some(window) = window_handle.upgrade() {
                    window.set_status(SharedString::from("Start node cannot be deleted"));
                }
                return;
            }

            let mut removed_index = None;
            for index in 0..nodes.row_count() {
                if nodes.row_data(index).is_some_and(|row| row.id == node_id) {
                    removed_index = Some(index);
                    break;
                }
            }
            if let Some(index) = removed_index {
                nodes.remove(index);
            }

            let mut remaining = Vec::new();
            for index in 0..links.row_count() {
                if let Some(link) = links.row_data(index) {
                    let start_node = node_id_from_pin(link.start_pin_id);
                    let end_node = node_id_from_pin(link.end_pin_id);
                    if start_node != node_id && end_node != node_id {
                        remaining.push(link);
                    }
                }
            }
            links.clear();
            for link in remaining {
                links.push(link);
            }

            if let Some(window) = window_handle.upgrade() {
                window
                    .global::<NodeEditorInternalCallbacks>()
                    .invoke_remove_node(node_id);
                window.set_editor_visible(false);
                window.set_editor_open(false);
                window.set_editing_node_id(0);
                is_dirty.set(true);
                window.set_is_dirty(true);
                window.set_status(SharedString::from("Unsaved changes"));
            }
            logs.push(LogRow {
                time: SharedString::from("now"),
                level: SharedString::from("INFO"),
                message: SharedString::from("Node deleted"),
            });
        }
    });

    window.on_delete_selected({
        let nodes = nodes.clone();
        let links = links.clone();
        let is_dirty = is_dirty.clone();
        let window_handle = window.as_weak();
        move || {
            let mut deleted_ids = Vec::new();
            let previous_link_count = links.row_count();
            for index in (0..nodes.row_count()).rev() {
                if nodes
                    .row_data(index)
                    .is_some_and(|row| row.selected && !row.kind_key.as_str().starts_with("Start"))
                    && let Some(row) = nodes.row_data(index)
                {
                    deleted_ids.push(row.id);
                    nodes.remove(index);
                }
            }

            let mut remaining = Vec::new();
            for index in 0..links.row_count() {
                if let Some(link) = links.row_data(index) {
                    let start_node = node_id_from_pin(link.start_pin_id);
                    let end_node = node_id_from_pin(link.end_pin_id);
                    if !deleted_ids.contains(&start_node)
                        && !deleted_ids.contains(&end_node)
                        && !link.selected
                    {
                        remaining.push(link);
                    }
                }
            }
            links.clear();
            for link in remaining {
                links.push(link);
            }

            if let Some(window) = window_handle.upgrade() {
                let changed = !deleted_ids.is_empty() || links.row_count() != previous_link_count;
                for id in deleted_ids {
                    window
                        .global::<NodeEditorInternalCallbacks>()
                        .invoke_remove_node(id);
                }
                window.set_editor_visible(false);
                window.set_editor_open(false);
                window.set_editing_node_id(0);
                if changed {
                    is_dirty.set(true);
                    window.set_is_dirty(true);
                }
                if changed {
                    window.set_status(SharedString::from("Unsaved changes"));
                }
            }
        }
    });

    window.on_clear_logs({
        let logs = logs.clone();
        move || logs.clear()
    });

    window.on_save_workflow({
        let nodes = nodes.clone();
        let links = links.clone();
        let current_path = current_path.clone();
        let workflows = workflows.clone();
        let logs = logs.clone();
        let is_dirty = is_dirty.clone();
        let window_handle = window.as_weak();
        move || {
            if let Some(window) = window_handle.upgrade() {
                let existing_path = current_path.borrow().clone();
                match save_current_flow(
                    &nodes,
                    &links,
                    existing_path.as_deref(),
                    window.get_workflow_name().as_str(),
                ) {
                    Ok(Some(saved_path)) => {
                        *current_path.borrow_mut() = Some(saved_path);
                        let active_path = current_path.borrow().clone();
                        if let Err(error) =
                            refresh_workflow_rows(&workflows, active_path.as_deref(), None)
                        {
                            logs.push(LogRow {
                                time: SharedString::from("now"),
                                level: SharedString::from("ERROR"),
                                message: SharedString::from(format!(
                                    "Flow list refresh failed: {error}"
                                )),
                            });
                        }
                        is_dirty.set(false);
                        window.set_is_dirty(false);
                        window.set_status(SharedString::from("Saved"));
                    }
                    Ok(None) => window.set_status(SharedString::from("Save cancelled")),
                    Err(error) => {
                        window.set_status(SharedString::from(format!("Save failed: {error}")));
                    }
                }
            }
        }
    });

    let is_running = Rc::new(Cell::new(false));
    let active_cancel = Rc::new(RefCell::new(None::<Arc<AtomicBool>>));
    window.on_run_selected({
        let nodes = nodes.clone();
        let links = links.clone();
        let logs = logs.clone();
        let run_sender = run_sender.clone();
        let current_path = current_path.clone();
        let is_running = is_running.clone();
        let active_cancel = active_cancel.clone();
        let window_handle = window.as_weak();
        move || {
            if is_running.get() {
                return;
            }
            let path = current_path
                .borrow()
                .clone()
                .unwrap_or_else(|| PathBuf::from("flows/new-flow.json"));
            let (id, _) = match workflow_identity(&path) {
                Ok(identity) => identity,
                Err(error) => {
                    if let Some(window) = window_handle.upgrade() {
                        window.set_status(SharedString::from(format!("Run failed: {error}")));
                    }
                    return;
                }
            };
            let name = window_handle
                .upgrade()
                .map(|window| window.get_workflow_name())
                .unwrap_or_default();
            let workflow = match build_designer_workflow(&nodes, &links, &id, name.as_str()) {
                Ok(workflow) => workflow,
                Err(error) => {
                    logs.push(LogRow {
                        time: SharedString::from("now"),
                        level: SharedString::from("ERROR"),
                        message: SharedString::from(error.clone()),
                    });
                    if let Some(window) = window_handle.upgrade() {
                        window.set_status(SharedString::from(format!("Run failed: {error}")));
                    }
                    return;
                }
            };
            let Some(start) = workflow
                .nodes
                .iter()
                .find(|node| node.kind == model::NodeKind::Start)
            else {
                return;
            };
            for index in 0..nodes.row_count() {
                if let Some(mut row) = nodes.row_data(index) {
                    row.state = 0;
                    nodes.set_row_data(index, row);
                }
            }
            let cancelled = Arc::new(AtomicBool::new(false));
            let start_node_id = start.id.clone();
            let request = RunRequest {
                workflow,
                start_node_id,
                cancelled: cancelled.clone(),
            };
            if let Err(error) = run_sender.send(request) {
                let message = format!("Could not start workflow worker: {error}");
                logs.push(LogRow {
                    time: SharedString::from("now"),
                    level: SharedString::from("ERROR"),
                    message: SharedString::from(message.clone()),
                });
                if let Some(window) = window_handle.upgrade() {
                    window.set_status(SharedString::from(message));
                }
                return;
            }
            *active_cancel.borrow_mut() = Some(cancelled);
            is_running.set(true);
            logs.push(LogRow {
                time: SharedString::from("now"),
                level: SharedString::from("RUN"),
                message: SharedString::from("Starting selected flow"),
            });
            if let Some(window) = window_handle.upgrade() {
                window.set_status(SharedString::from("Running flow"));
            }
        }
    });

    window.on_stop_requested({
        let active_cancel = active_cancel.clone();
        move || {
            if let Some(cancelled) = active_cancel.borrow().as_ref() {
                cancelled.store(true, Ordering::Relaxed);
            }
        }
    });

    window.on_executor_event({
        let nodes = nodes.clone();
        let logs = logs.clone();
        let is_running = is_running.clone();
        let active_cancel = active_cancel.clone();
        let window_handle = window.as_weak();
        move |node_id, state, message, output| {
            if node_id != 0 {
                for index in 0..nodes.row_count() {
                    if let Some(mut row) = nodes.row_data(index)
                        && row.id == node_id
                    {
                        row.state = state;
                        if state == 2 {
                            row.details = output.clone();
                        } else if state == 3 {
                            row.details = message.clone();
                        }
                        nodes.set_row_data(index, row);
                        break;
                    }
                }
            }
            let level = match state {
                1 => "RUN",
                2 => "INFO",
                3 => "ERROR",
                4 => "WARN",
                5 => "DONE",
                _ => "WARN",
            };
            logs.push(LogRow {
                time: SharedString::from("now"),
                level: SharedString::from(level),
                message: SharedString::from(if output.is_empty() {
                    message.to_string()
                } else {
                    format!("{message}: {output}")
                }),
            });
            if state == 3 || state == 4 || state == 5 {
                is_running.set(false);
                *active_cancel.borrow_mut() = None;
            }
            if let Some(window) = window_handle.upgrade() {
                window.set_status(SharedString::from(match state {
                    1 => format!("Running node {node_id}"),
                    2 => format!("Node {node_id} succeeded"),
                    3 => format!("Failed: {message}"),
                    4 => "Stopped".to_string(),
                    5 => "Completed".to_string(),
                    _ => message.to_string(),
                }));
            }
        }
    });

    let cron_timer = slint::Timer::default();
    cron_timer.start(slint::TimerMode::Repeated, Duration::from_millis(500), {
        let scheduler = scheduler.clone();
        move || scheduler.borrow_mut().tick()
    });

    window.run()?;
    Ok(())
}

fn refresh_cron_schedule(
    scheduler: &Rc<RefCell<scheduler::Scheduler>>,
    nodes: &Rc<VecModel<NodeRow>>,
    window: slint::Weak<MainWindow>,
) -> Result<(), String> {
    let cron_expression = (0..nodes.row_count())
        .filter_map(|index| nodes.row_data(index))
        .find(|row| row.kind_key.as_str() == "StartCron")
        .filter(|row| row.enabled)
        .map(|row| row.config.to_string());

    scheduler
        .borrow_mut()
        .set_cron(cron_expression.as_deref(), move || {
            if let Some(window) = window.upgrade() {
                window.invoke_run_selected();
            }
        })
}

fn save_designer_workflow(
    nodes: &Rc<VecModel<NodeRow>>,
    links: &Rc<VecModel<LinkData>>,
    path: &Path,
    name: &str,
) -> Result<PathBuf, String> {
    let (id, _) = workflow_identity(path)?;
    let workflow = build_designer_workflow(nodes, links, &id, name)?;
    validate_flow_edges(&workflow)?;
    storage::save_workflow(path, &workflow).map_err(|error| error.to_string())?;
    Ok(path.to_path_buf())
}

fn save_current_flow(
    nodes: &Rc<VecModel<NodeRow>>,
    links: &Rc<VecModel<LinkData>>,
    current_path: Option<&Path>,
    name: &str,
) -> Result<Option<PathBuf>, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("workflow name must not be empty".to_string());
    }
    let path = match current_path {
        Some(path) => path.to_path_buf(),
        None => {
            let suggested_name = format!("{}.json", workflow_file_stem(name));
            let Some(path) = rfd::FileDialog::new()
                .add_filter("Runix workflows", &["json"])
                .set_directory("flows")
                .set_file_name(&suggested_name)
                .save_file()
            else {
                return Ok(None);
            };
            path
        }
    };
    if !path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
    {
        return Err("workflow files must use the .json extension".to_string());
    }
    save_designer_workflow(nodes, links, &path, name).map(Some)
}

fn pick_workflow_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Runix workflows", &["json"])
        .set_directory("flows")
        .pick_file()
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
        })
}

fn workflow_file_stem(name: &str) -> String {
    let mut stem = String::new();
    let mut separator = false;
    for character in name.chars() {
        if character.is_ascii_alphanumeric() {
            if separator && !stem.is_empty() {
                stem.push('-');
            }
            stem.push(character.to_ascii_lowercase());
            separator = false;
        } else {
            separator = true;
        }
    }
    if stem.is_empty() {
        "untitled-flow".to_string()
    } else {
        stem
    }
}

fn workflow_identity(path: &Path) -> Result<(String, String), String> {
    match storage::load_workflow(path) {
        Ok(workflow) => Ok((workflow.id, workflow.name)),
        Err(storage::StorageError::Io { source, .. })
            if source.kind() == std::io::ErrorKind::NotFound =>
        {
            let id = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("new-flow")
                .to_string();
            Ok((id.clone(), id))
        }
        Err(error) => Err(error.to_string()),
    }
}

fn build_designer_workflow(
    nodes: &Rc<VecModel<NodeRow>>,
    links: &Rc<VecModel<LinkData>>,
    id: &str,
    name: &str,
) -> Result<model::Workflow, String> {
    let rows = (0..nodes.row_count())
        .filter_map(|index| nodes.row_data(index))
        .collect::<Vec<_>>();
    let start_count = rows
        .iter()
        .filter(|row| row.kind_key.as_str().starts_with("Start"))
        .count();
    if start_count != 1 {
        return Err(format!(
            "a flow must contain exactly one Start node; found {start_count}"
        ));
    }

    let workflow_nodes = rows
        .iter()
        .map(|row| -> Result<model::Node, String> {
            let kind = match row.kind_key.as_str() {
                "StartManual" | "StartCron" => model::NodeKind::Start,
                "Command" => model::NodeKind::Command,
                "Delay" => model::NodeKind::Delay,
                other => return Err(format!("unsupported node kind '{other}'")),
            };
            let config = match kind {
                model::NodeKind::Start => {
                    if row.kind_key.as_str() == "StartCron" && row.enabled {
                        row.config
                            .parse::<rcron::Schedule>()
                            .map_err(|error| format!("invalid CRON expression: {error}"))?;
                    }
                    serde_json::json!({
                        "enabled": row.enabled,
                        "mode": if row.kind_key.as_str() == "StartCron" { "Cron" } else { "Manual" },
                        "cron": if row.kind_key.as_str() == "StartCron" { row.config.as_str() } else { "" },
                    })
                }
                model::NodeKind::Command => {
                    if row.program.trim().is_empty() {
                        return Err("command node requires a command".to_string());
                    }
                    let config = model::CommandConfig {
                        program: row.program.to_string(),
                        args: row
                            .args
                            .split_whitespace()
                            .map(str::to_string)
                            .collect(),
                        cwd: (!row.cwd.trim().is_empty()).then(|| row.cwd.to_string()),
                    };
                    serde_json::to_value(config).map_err(|error| error.to_string())?
                }
                model::NodeKind::Delay => {
                    let config = model::DelayConfig {
                        duration_ms: row
                            .config
                            .parse::<u64>()
                            .map_err(|error| format!("invalid delay milliseconds: {error}"))?,
                    };
                    serde_json::to_value(config).map_err(|error| error.to_string())?
                }
            };
            Ok(model::Node {
                id: row.id.to_string(),
                kind,
                position: model::Position { x: row.x, y: row.y },
                config,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;

    let edges = (0..links.row_count())
        .filter_map(|index| links.row_data(index))
        .map(|link| {
            let from = node_id_from_pin(link.start_pin_id).to_string();
            let to = node_id_from_pin(link.end_pin_id).to_string();
            model::Edge { from, to }
        })
        .collect();

    let workflow = model::Workflow {
        id: id.to_string(),
        name: name.to_string(),
        version: model::WORKFLOW_VERSION,
        nodes: workflow_nodes,
        edges,
    };

    validate_flow_edges(&workflow)?;
    Ok(workflow)
}

fn report_open_error(window: &MainWindow, logs: &VecModel<LogRow>, error: String) {
    window.set_status(SharedString::from(format!("Open failed: {error}")));
    logs.push(LogRow {
        time: SharedString::from("now"),
        level: SharedString::from("ERROR"),
        message: SharedString::from(format!("Could not open workflow: {error}")),
    });
}

fn load_designer_workflow(path: impl AsRef<Path>) -> Result<(Vec<NodeRow>, Vec<LinkData>), String> {
    let workflow = storage::load_workflow(path).map_err(|error| error.to_string())?;
    validate_flow_edges(&workflow)?;
    let mut rows = Vec::with_capacity(workflow.nodes.len());
    for node in &workflow.nodes {
        let id = node
            .id
            .parse::<i32>()
            .map_err(|error| format!("invalid node id '{}': {error}", node.id))?;
        let (title, subtitle, kind_label, accent, kind_key, config): (
            &str,
            &str,
            &str,
            Color,
            &str,
            String,
        ) = match node.kind {
            model::NodeKind::Start => {
                let cron_mode = node.config.get("mode").and_then(|v| v.as_str()) == Some("Cron")
                    || node.config.get("expression").is_some();
                let cron = node
                    .config
                    .get("cron")
                    .or_else(|| node.config.get("expression"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("0 */5 * * * *");
                (
                    "Start",
                    if cron_mode {
                        "CRON start"
                    } else {
                        "Manual start"
                    },
                    "START",
                    if cron_mode {
                        Color::from_rgb_u8(239, 199, 94)
                    } else {
                        Color::from_rgb_u8(106, 197, 232)
                    },
                    if cron_mode {
                        "StartCron"
                    } else {
                        "StartManual"
                    },
                    cron.to_string(),
                )
            }
            model::NodeKind::Command => {
                let command: model::CommandConfig = serde_json::from_value(node.config.clone())
                    .map_err(|error| {
                        format!("invalid command config for node '{}': {error}", node.id)
                    })?;
                if command.program.trim().is_empty() {
                    return Err(format!("command node '{}' has no program", node.id));
                }
                (
                    "Command",
                    "Execute command",
                    "COMMAND",
                    Color::from_rgb_u8(115, 189, 115),
                    "Command",
                    format!("{} {}", command.program, command.args.join(" ")),
                )
            }
            model::NodeKind::Delay => {
                let milliseconds = node
                    .config
                    .get("duration_ms")
                    .or_else(|| node.config.get("milliseconds"))
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| format!("delay node '{}' needs milliseconds", node.id))?;
                (
                    "Delay",
                    "Wait in milliseconds",
                    "DELAY",
                    Color::from_rgb_u8(217, 154, 89),
                    "Delay",
                    milliseconds.to_string(),
                )
            }
        };
        let mut row = node_row(
            id,
            node.position.x,
            node.position.y,
            title,
            subtitle,
            kind_label,
            accent,
            kind_key,
            &config,
        );
        if node.kind == model::NodeKind::Command {
            let command: model::CommandConfig = serde_json::from_value(node.config.clone())
                .map_err(|error| {
                    format!("invalid command config for node '{}': {error}", node.id)
                })?;
            row.program = SharedString::from(command.program);
            row.args = SharedString::from(command.args.join(" "));
            row.cwd = SharedString::from(command.cwd.unwrap_or_default());
            row.subtitle = row.program.clone();
        }
        row.enabled = node
            .config
            .get("enabled")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        if row.kind_key.as_str().starts_with("Start") {
            row.subtitle = SharedString::from(match (row.kind_key.as_str(), row.enabled) {
                ("StartCron", true) => "CRON start (enabled)",
                ("StartCron", false) => "CRON start (disabled)",
                (_, true) => "Manual start (enabled)",
                (_, false) => "Manual start (disabled)",
            });
        }
        row.details = SharedString::from(match row.kind_key.as_str() {
            "StartCron" => format!("Enabled: {} | CRON: {}", row.enabled, row.config),
            "StartManual" => format!("Enabled: {} | Manual start", row.enabled),
            "Command" => format!(
                "Execute {} {}{}",
                row.program,
                row.args,
                if row.cwd.is_empty() {
                    String::new()
                } else {
                    format!(" in {}", row.cwd)
                }
            ),
            "Delay" => format!("Wait {} ms", row.config),
            _ => String::new(),
        });
        rows.push(row);
    }

    let ids = rows
        .iter()
        .map(|row| row.id)
        .collect::<std::collections::HashSet<_>>();
    let mut loaded_links = Vec::with_capacity(workflow.edges.len());
    for (index, edge) in workflow.edges.iter().enumerate() {
        let from = edge
            .from
            .parse::<i32>()
            .map_err(|error| format!("invalid edge source '{}': {error}", edge.from))?;
        let to = edge
            .to
            .parse::<i32>()
            .map_err(|error| format!("invalid edge target '{}': {error}", edge.to))?;
        if !ids.contains(&from) || !ids.contains(&to) {
            return Err(format!(
                "edge references missing node: {} -> {}",
                edge.from, edge.to
            ));
        }
        let id = i32::try_from(index + 1)
            .map_err(|error| format!("too many workflow connections: {error}"))?;
        loaded_links.push(LinkData {
            id,
            start_pin_id: from * 2 + 1,
            end_pin_id: to * 2,
            color: Color::from_rgb_u8(106, 197, 232),
            selected: false,
            line_width: 2.5,
            status: -1,
            accent: 0,
            dimmed: false,
        });
    }
    Ok((rows, loaded_links))
}

fn validate_flow_edges(workflow: &model::Workflow) -> Result<(), String> {
    let start_count = workflow
        .nodes
        .iter()
        .filter(|node| node.kind == model::NodeKind::Start)
        .count();
    if start_count != 1 {
        return Err(format!(
            "a flow must contain exactly one Start node; found {start_count}"
        ));
    }
    let start_id = workflow
        .nodes
        .iter()
        .find(|node| node.kind == model::NodeKind::Start)
        .map(|node| node.id.as_str())
        .ok_or_else(|| "flow has no Start node".to_string())?;
    for edge in &workflow.edges {
        if edge.to == start_id {
            return Err("the Start node cannot have an incoming connection".to_string());
        }
        if !workflow.nodes.iter().any(|node| node.id == edge.from)
            || !workflow.nodes.iter().any(|node| node.id == edge.to)
        {
            return Err("connection references a missing node".to_string());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_and_output_pins_map_to_their_owning_node() {
        assert_eq!(node_id_from_pin(2), 1);
        assert_eq!(node_id_from_pin(3), 1);
        assert_eq!(node_id_from_pin(4), 2);
        assert_eq!(node_id_from_pin(5), 2);
    }

    #[test]
    fn link_pins_normalize_regardless_of_drag_direction() {
        assert_eq!(normalize_link_pins(3, 4), Some((3, 4)));
        assert_eq!(normalize_link_pins(4, 3), Some((3, 4)));
        assert_eq!(normalize_link_pins(2, 4), None);
        assert_eq!(normalize_link_pins(3, 5), None);
    }

    fn workflow(nodes: Vec<model::Node>, edges: Vec<model::Edge>) -> model::Workflow {
        model::Workflow {
            id: "test".to_string(),
            name: "Test flow".to_string(),
            version: model::WORKFLOW_VERSION,
            nodes,
            edges,
        }
    }

    fn node(id: &str, kind: model::NodeKind) -> model::Node {
        model::Node {
            id: id.to_string(),
            kind,
            position: model::Position { x: 0.0, y: 0.0 },
            config: serde_json::json!({}),
        }
    }

    #[test]
    fn flow_requires_exactly_one_start() {
        let empty = workflow(vec![node("1", model::NodeKind::Command)], vec![]);
        let multiple = workflow(
            vec![
                node("1", model::NodeKind::Start),
                node("2", model::NodeKind::Start),
            ],
            vec![],
        );

        assert!(validate_flow_edges(&empty).is_err());
        assert!(validate_flow_edges(&multiple).is_err());
    }

    #[test]
    fn start_cannot_have_an_incoming_connection() {
        let flow = workflow(
            vec![
                node("1", model::NodeKind::Start),
                node("2", model::NodeKind::Delay),
            ],
            vec![model::Edge {
                from: "2".to_string(),
                to: "1".to_string(),
            }],
        );

        assert!(validate_flow_edges(&flow).is_err());
    }
}
