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

    pub fn set_cron(
        &mut self,
        expression: Option<&str>,
        callback: impl FnMut() + 'static,
    ) -> Result<(), String> {
        self.jobs = JobScheduler::new();
        if let Some(expression) = expression {
            let schedule = expression
                .parse()
                .map_err(|error| format!("invalid CRON expression: {error}"))?;
            self.jobs.add(Job::new(schedule, callback));
        }
        Ok(())
    }

    pub fn tick(&mut self) {
        self.jobs.tick();
    }

    pub fn clear(&mut self) {
        self.jobs = JobScheduler::new();
    }
}

impl Default for Scheduler {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_the_example_twenty_second_schedule() {
        let mut scheduler = Scheduler::new();
        assert!(scheduler.set_cron(Some("*/20 * * * * *"), || {}).is_ok());
    }

    #[test]
    fn invalid_schedule_is_reported_and_clears_the_previous_job() {
        let mut scheduler = Scheduler::new();
        scheduler.set_cron(Some("*/20 * * * * *"), || {}).unwrap();
        assert!(scheduler.set_cron(Some("invalid"), || {}).is_err());
        scheduler.tick();
    }
}
