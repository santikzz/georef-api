use laravel::schedule::{self, Schedule, Weekday};

mod import;
mod tokens;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    // the scheduler uses utc: 04:00 is 01:00 in argentina. an unchanged file is a no-op.
    // no overlap lock here: the command refuses to start while another import runs
    schedule.command("georef:import").weekly_on(Weekday::Sunday, "04:00");
}
