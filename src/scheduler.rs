use rcron::{Job, JobScheduler};

pub struct Scheduler {
    jobs: JobScheduler<'static>,
}

impl Scheduler {
    pub fn new() -> Self {
        Self {
            jobs: JobScheduler::new(),
        }
    }

    #[allow(dead_code)]
    pub fn add(&mut self, expression: &str) -> Result<(), String> {
        let schedule = expression
            .parse()
            .map_err(|error| format!("invalid CRON expression: {error}"))?;
        self.jobs.add(Job::new(schedule, || {}));
        Ok(())
    }

    pub fn tick(&mut self) {
        self.jobs.tick();
    }
}

impl Default for Scheduler {
    fn default() -> Self {
        Self::new()
    }
}
