mod executor;
mod model;
mod scheduler;
mod storage;

use slint_node_editor as _;

slint::include_modules!();

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut scheduler = scheduler::Scheduler::new();
    scheduler.tick();

    let window = MainWindow::new()?;

    window.on_run_workflow({
        let window_handle = window.as_weak();
        move || {
            let status = match run_example_workflow() {
                Ok(message) => message,
                Err(error) => format!("Workflow failed: {error}"),
            };

            if let Some(window) = window_handle.upgrade() {
                window.set_status(status.into());
            }
        }
    });

    window.run()?;
    Ok(())
}

fn run_example_workflow() -> Result<String, Box<dyn std::error::Error>> {
    let workflow = storage::load_workflow("flows/example.json")?;
    let executor = executor::WorkflowExecutor;
    let context = executor::NodeCtx {
        workflow_id: workflow.id.clone(),
    };

    for node in &workflow.nodes {
        executor.execute(node, &context)?;
    }

    Ok(format!("Completed workflow '{}'", workflow.name))
}
