use std::time::Instant;

use laravel::console::{Console, command};

use crate::actions::import::{self, DATASETS, Outcome};

/// Download the georef bulk files and load them into the database.
#[command("georef:import")]
pub async fn import_georef(
    /// Import only these datasets, separated by commas.
    #[arg(long, value_delimiter = ',')]
    only: Vec<String>,
    /// Import also when the data did not change, accept a much smaller file, and do not check for a running import.
    #[arg(long)]
    force: bool,
    console: &mut Console,
) -> laravel::Result<u8> {
    let names = DATASETS.map(|dataset| dataset.name);

    if let Some(unknown) = only.iter().find(|name| !names.contains(&name.as_str())) {
        console.error(format!(
            "Unknown dataset `{unknown}`. The datasets are: {}.",
            names.join(", ")
        ));

        return Ok(1);
    }

    if !force && import::is_running().await? {
        console.error("An import is running. Use --force when no import runs.");

        return Ok(1);
    }

    let dir = laravel::config().app.storage_path("app/georef");
    let mut failed = false;

    for dataset in DATASETS {
        if !only.is_empty() && !only.iter().any(|name| name == dataset.name) {
            continue;
        }

        let started = Instant::now();
        let outcome = import::run(&dataset, &dir, force).await;
        let seconds = started.elapsed().as_secs();

        match outcome {
            Ok(Outcome::UpToDate) => console.info(format!("{}: up to date", dataset.name)),
            Ok(Outcome::Done {
                version,
                rows,
                skipped,
                retired,
            }) => console.success(format!(
                "{}: version {version}, {rows} rows loaded, {skipped} skipped without geometry, {retired} retired, {seconds} s",
                dataset.name
            )),
            Err(error) => {
                failed = true;
                console.error(format!("{}: failed after {seconds} s: {error:#}", dataset.name));
                laravel::report(error);
            }
        }
    }

    Ok(u8::from(failed))
}
