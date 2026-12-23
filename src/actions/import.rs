use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use laravel::db;
use laravel::http::client::{self, Backoff};
use laravel::prelude::*;
use laravel::stream::TryStreamExt;
use laravel::task;
use serde::Deserialize;
use tokio::fs::{self, File, OpenOptions};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use crate::config::georef::Georef;

const USER_AGENT: &str = "georef-api";
const TRIES: u32 = 5;
const FIRST_BACKOFF: Duration = Duration::from_secs(5);

// a polygon line can be several megabytes, so a batch has a byte limit too
const BATCH_LINES: i64 = 1000;
const BATCH_BYTES: usize = 8 * 1024 * 1024;

// a progress line at every tenth of a download or a load
const PROGRESS_STEPS: u64 = 10;

#[derive(Debug, Clone, Copy)]
enum Table {
    Places,
    Streets,
    Blocks,
    Intersections,
}

/// One georef bulk file. The name of a place dataset is also the `kind` of its rows.
#[derive(Debug, Clone, Copy)]
pub struct Dataset {
    pub name: &'static str,
    table: Table,
}

/// The georef datasets in import order. The two largest come last.
pub const DATASETS: [Dataset; 9] = [
    Dataset::new("provincias", Table::Places),
    Dataset::new("departamentos", Table::Places),
    Dataset::new("gobiernos_locales", Table::Places),
    Dataset::new("localidades_censales", Table::Places),
    Dataset::new("asentamientos", Table::Places),
    Dataset::new("localidades", Table::Places),
    Dataset::new("calles", Table::Streets),
    Dataset::new("cuadras", Table::Blocks),
    Dataset::new("intersecciones", Table::Intersections),
];

impl Dataset {
    const fn new(name: &'static str, table: Table) -> Self {
        Self { name, table }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    UpToDate,
    Done {
        version: String,
        rows: i64,
        /// Records without a geometry in a table that needs one.
        skipped: i64,
        retired: i64,
    },
}

/// Import one dataset: download its file into `dir` and load it. An unchanged file is a no-op
/// unless `force` is set. A failure is also written to the `imports` row of the run.
pub async fn run(dataset: &Dataset, dir: &Path, force: bool) -> laravel::Result<Outcome> {
    tracing::info!(dataset = dataset.name, "checking the remote file");

    let remote = remote_file(dataset).await?;

    if !force && last_etag(dataset, true).await?.as_deref() == Some(&remote.etag) {
        return Ok(Outcome::UpToDate);
    }

    // the files in `dir` come from the last run, whatever its end was
    let resumable = last_etag(dataset, false).await?.as_deref() == Some(&remote.etag);

    let import_id = db::query!(
        "INSERT INTO imports (dataset, etag, status) VALUES ({dataset.name}, {remote.etag}, 'running') RETURNING id"
    )
    .insert_returning_id()
    .await?
    .expect("the insert returns the id");

    let outcome: laravel::Result<Outcome> = async {
        let file = fetch(dataset, &remote, dir, resumable).await?;
        let outcome = load(dataset, &file, import_id, force).await?;

        remove(&file).await?;

        Ok(outcome)
    }
    .await;

    if let Err(error) = &outcome {
        let reason = format!("{error:#}");

        db::query!(
            "UPDATE imports SET status = 'failed', error = {reason}, finished_at = now() WHERE id = {import_id}"
        )
        .update()
        .await?;
    }

    outcome
}

/// Whether an import started in the last 6 hours and did not finish.
pub async fn is_running() -> laravel::Result<bool> {
    let running = db::query!(
        "SELECT EXISTS (
             SELECT 1 FROM imports WHERE status = 'running' AND started_at > now() - interval '6 hours'
         )"
    )
    .scalar::<bool>()
    .await?;

    Ok(running.unwrap_or(false))
}

struct RemoteFile {
    url: String,
    etag: String,
    size: u64,
}

async fn remote_file(dataset: &Dataset) -> laravel::Result<RemoteFile> {
    let base = laravel::config().section::<Georef>().bulk_url.clone();
    let url = format!("{}/{}.ndjson", base.trim_end_matches('/'), dataset.name);

    let response = client::head(&url)
        .user_agent(USER_AGENT)
        .retry(TRIES, Backoff::exponential(FIRST_BACKOFF))
        .await?;

    let etag = response.header("etag").map(str::to_owned);
    let size = response.header("content-length").and_then(|size| size.parse().ok());

    match (etag, size) {
        (Some(etag), Some(size)) => Ok(RemoteFile { url, etag, size }),
        _ => Err(laravel::Error::msg(format!(
            "the answer for {url} has no ETag or Content-Length"
        ))),
    }
}

/// The etag of the last import of the dataset, or of its last import that is done.
async fn last_etag(dataset: &Dataset, done_only: bool) -> laravel::Result<Option<String>> {
    let etag = db::query!(
        "SELECT etag FROM imports
         WHERE dataset = {dataset.name} AND (status = 'done' OR NOT {done_only})
         ORDER BY id DESC LIMIT 1"
    )
    .scalar::<Option<String>>()
    .await?;

    Ok(etag.flatten())
}

/// The complete file of the dataset in `dir`: the file that a failed load kept, or a download.
async fn fetch(dataset: &Dataset, remote: &RemoteFile, dir: &Path, resumable: bool) -> laravel::Result<PathBuf> {
    let file = dir.join(format!("{}.ndjson", dataset.name));
    let part = dir.join(format!("{}.ndjson.part", dataset.name));

    fs::create_dir_all(dir).await?;

    if !resumable {
        remove(&file).await?;
        remove(&part).await?;
    }

    if fs::try_exists(&file).await? {
        return Ok(file);
    }

    download(dataset, remote, &part).await?;
    fs::rename(&part, &file).await?;

    Ok(file)
}

async fn download(dataset: &Dataset, remote: &RemoteFile, part: &Path) -> laravel::Result<()> {
    let mut attempt = 1;

    while let Err(error) = download_rest(dataset, remote, part).await {
        if attempt == TRIES {
            return Err(error.context(format!("the download failed {TRIES} times")));
        }

        tracing::warn!(
            dataset = dataset.name,
            attempt,
            "the download stopped, it resumes after a pause: {error:#}"
        );

        task::sleep(FIRST_BACKOFF * 2_u32.pow(attempt - 1)).await;
        attempt += 1;
    }

    Ok(())
}

/// Download what `part` does not have yet.
async fn download_rest(dataset: &Dataset, remote: &RemoteFile, part: &Path) -> laravel::Result<()> {
    let have = match fs::metadata(part).await {
        Ok(file) if file.len() <= remote.size => file.len(),
        _ => 0,
    };

    if have == remote.size {
        return Ok(());
    }

    let mut request = client::get(&remote.url).user_agent(USER_AGENT).ensure_successful();

    if have > 0 {
        request = request
            .header("range", format!("bytes={have}-"))
            .header("if-range", &remote.etag);
    }

    let response = request.stream().await?;

    // an answer other than 206 holds the whole file, so the part starts again
    let resumed = response.status() == 206;
    let mut size = if resumed { have } else { 0 };

    tracing::info!(
        dataset = dataset.name,
        "the download starts at {} of {} MB",
        size >> 20,
        remote.size >> 20
    );

    let step = |bytes: u64| bytes * PROGRESS_STEPS / remote.size;

    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .append(resumed)
        .truncate(!resumed)
        .open(part)
        .await?;

    let mut chunks = response.chunks();

    while let Some(chunk) = chunks.try_next().await? {
        file.write_all(&chunk).await?;

        let before = size;
        size += chunk.len() as u64;

        if step(size) > step(before) {
            tracing::info!(
                dataset = dataset.name,
                "downloaded {} of {} MB ({}%)",
                size >> 20,
                remote.size >> 20,
                size * 100 / remote.size
            );
        }
    }

    file.flush().await?;

    if size != remote.size {
        return Err(laravel::Error::msg(format!(
            "the download ended at {size} of {} bytes",
            remote.size
        )));
    }

    Ok(())
}

#[derive(Deserialize)]
struct Metadata {
    version: String,
    cantidad: i64,
}

/// Load a bulk file: upsert its records, retire the rows that it no longer has, finish the import.
async fn load(dataset: &Dataset, file: &Path, import_id: i64, force: bool) -> laravel::Result<Outcome> {
    let mut lines = BufReader::with_capacity(1 << 20, File::open(file).await?).lines();

    let first = lines.next_line().await?.unwrap_or_default();
    let metadata: Metadata = serde_json::from_str(&first).context("the first line is not the georef metadata")?;

    let active = active_rows(dataset).await?;

    if !force && metadata.cantidad * 10 < active * 9 {
        return Err(laravel::Error::msg(format!(
            "the file has {} records and the table has {active} active rows: use --force to accept the smaller file",
            metadata.cantidad
        )));
    }

    tracing::info!(
        dataset = dataset.name,
        "loading {} records of version {}",
        metadata.cantidad,
        metadata.version
    );

    let step = |records: i64| records * PROGRESS_STEPS as i64 / metadata.cantidad.max(1);
    let mut batch = String::from("[");
    let (mut pending, mut read, mut rows) = (0, 0, 0);

    loop {
        let line = lines.next_line().await?;

        if let Some(record) = line.as_deref().map(str::trim)
            && !record.is_empty()
        {
            if pending > 0 {
                batch.push(',');
            }

            batch.push_str(record);
            pending += 1;
        }

        let full = pending == BATCH_LINES || batch.len() >= BATCH_BYTES;

        if pending > 0 && (full || line.is_none()) {
            batch.push(']');
            rows += upsert(dataset, &batch, import_id).await?;

            if step(read + pending) > step(read) {
                tracing::info!(
                    dataset = dataset.name,
                    "loaded {} of {} records ({}%)",
                    read + pending,
                    metadata.cantidad,
                    (read + pending) * 100 / metadata.cantidad.max(1)
                );
            }

            read += pending;
            pending = 0;
            batch.truncate(1);
        }

        if line.is_none() {
            break;
        }
    }

    if read != metadata.cantidad {
        return Err(laravel::Error::msg(format!(
            "the file has {read} records and its metadata says {}",
            metadata.cantidad
        )));
    }

    let retired = retire(dataset, import_id).await?;
    remember_words(dataset).await?;

    db::query!(
        "UPDATE imports
         SET status = 'done', version = {metadata.version}, expected_rows = {metadata.cantidad},
             loaded_rows = {rows}, finished_at = now()
         WHERE id = {import_id}"
    )
    .update()
    .await?;

    analyze(dataset.table).await?;

    Ok(Outcome::Done {
        version: metadata.version,
        rows,
        skipped: read - rows,
        retired,
    })
}

/// Upsert a json array of georef records and return the number of rows written. A record without
/// a geometry gets a null `geom`, or no row in a table that needs one.
async fn upsert(dataset: &Dataset, batch: &str, import_id: i64) -> laravel::Result<i64> {
    let query = match dataset.table {
        // the structure method repairs an area into polygons only, the default method can add loose
        // lines to it. georef sends a settlement as a multipoint of one point, and the schema wants a point
        Table::Places => db::query!(
            "INSERT INTO places (
                 kind, id, name, name_norm, category, province_id, department_id, local_government_id,
                 census_locality_id, geom, outline, doc, import_id, retired_at
             )
             SELECT {dataset.name}::text, doc->>'id', doc->>'nombre', lower(unaccent(doc->>'nombre')),
                    doc->>'categoria',
                    CASE WHEN {dataset.name}::text = 'provincias' THEN doc->>'id' ELSE doc->'provincia'->>'id' END,
                    doc->'departamento'->>'id', doc->'gobierno_local'->>'id', doc->'localidad_censal'->>'id',
                    geom, CASE WHEN ST_Dimension(geom) = 2 THEN ST_SimplifyPreserveTopology(geom, 0.001) END,
                    doc - 'geometria', {import_id}, NULL
             FROM jsonb_array_elements({batch}::jsonb) AS record (doc),
                  LATERAL (
                      SELECT ST_MakeValid(
                          ST_SetSRID(ST_GeomFromGeoJSON(doc->>'geometria'), 4326), 'method=structure'
                      ) AS valid
                  ) AS repair,
                  LATERAL (
                      SELECT CASE WHEN ST_Dimension(valid) = 0 THEN ST_Centroid(valid) ELSE valid END AS geom
                  ) AS shape
             ON CONFLICT (kind, id) DO UPDATE SET
                 name = EXCLUDED.name, name_norm = EXCLUDED.name_norm, category = EXCLUDED.category,
                 province_id = EXCLUDED.province_id, department_id = EXCLUDED.department_id,
                 local_government_id = EXCLUDED.local_government_id,
                 census_locality_id = EXCLUDED.census_locality_id, geom = EXCLUDED.geom,
                 outline = EXCLUDED.outline, doc = EXCLUDED.doc, import_id = EXCLUDED.import_id,
                 retired_at = NULL"
        ),
        // georef files the streets of some cities under a neighbor town, all of olavarria under recalde for example.
        // a street stays in its town when it touches it. if not, it goes to the town that holds its middle
        Table::Streets => db::query!(
            "INSERT INTO streets (
                 id, name, name_norm, category, province_id, department_id, census_locality_id, locality_id,
                 geom, doc, import_id, retired_at
             )
             SELECT doc->>'id', doc->>'nombre', lower(unaccent(doc->>'nombre')), doc->>'categoria',
                    doc->'provincia'->>'id', COALESCE(town.department_id, doc->'departamento'->>'id'),
                    COALESCE(town.id, doc->'localidad_censal'->>'id'), doc->'localidad'->>'id', shape.geom,
                    doc - 'geometria', {import_id}, NULL
             FROM jsonb_array_elements({batch}::jsonb) AS record (doc)
             CROSS JOIN LATERAL (
                 SELECT ST_SetSRID(ST_GeomFromGeoJSON(doc->>'geometria'), 4326) AS geom
             ) AS shape
             LEFT JOIN LATERAL (
                 SELECT place.id, place.department_id
                 FROM places place
                 WHERE place.kind = 'localidades_censales'
                   AND place.retired_at IS NULL
                   AND place.province_id = record.doc->'provincia'->>'id'
                   AND ST_Intersects(place.geom, shape.geom)
                 ORDER BY place.id = record.doc->'localidad_censal'->>'id' DESC,
                          ST_Distance(place.geom, ST_PointOnSurface(shape.geom)),
                          place.id
                 LIMIT 1
             ) AS town ON true
             ON CONFLICT (id) DO UPDATE SET
                 name = EXCLUDED.name, name_norm = EXCLUDED.name_norm, category = EXCLUDED.category,
                 province_id = EXCLUDED.province_id, department_id = EXCLUDED.department_id,
                 census_locality_id = EXCLUDED.census_locality_id, locality_id = EXCLUDED.locality_id,
                 geom = EXCLUDED.geom, doc = EXCLUDED.doc, import_id = EXCLUDED.import_id, retired_at = NULL"
        ),
        Table::Blocks => db::query!(
            "INSERT INTO blocks (id, street_id, start_left, start_right, end_left, end_right, geom, import_id)
             SELECT doc->>'id', doc->'calle'->>'id',
                    (doc->'altura'->'inicio'->>'izquierda')::integer,
                    (doc->'altura'->'inicio'->>'derecha')::integer,
                    (doc->'altura'->'fin'->>'izquierda')::integer,
                    (doc->'altura'->'fin'->>'derecha')::integer,
                    ST_SetSRID(ST_GeomFromGeoJSON(doc->>'geometria'), 4326), {import_id}
             FROM jsonb_array_elements({batch}::jsonb) AS record (doc)
             WHERE doc->>'geometria' IS NOT NULL
             ON CONFLICT (id) DO UPDATE SET
                 street_id = EXCLUDED.street_id, start_left = EXCLUDED.start_left,
                 start_right = EXCLUDED.start_right, end_left = EXCLUDED.end_left,
                 end_right = EXCLUDED.end_right, geom = EXCLUDED.geom, import_id = EXCLUDED.import_id"
        ),
        Table::Intersections => db::query!(
            "INSERT INTO intersections (id, street_a_id, street_b_id, geom, import_id)
             SELECT doc->>'id', doc->'calle_a'->>'id', doc->'calle_b'->>'id',
                    ST_SetSRID(ST_GeomFromGeoJSON(doc->>'geometria'), 4326), {import_id}
             FROM jsonb_array_elements({batch}::jsonb) AS record (doc)
             WHERE doc->>'geometria' IS NOT NULL
             ON CONFLICT (id) DO UPDATE SET
                 street_a_id = EXCLUDED.street_a_id, street_b_id = EXCLUDED.street_b_id,
                 geom = EXCLUDED.geom, import_id = EXCLUDED.import_id"
        ),
    };

    Ok(query.insert().await?.rows_affected() as i64)
}

/// The rows of the dataset that lists show now.
async fn active_rows(dataset: &Dataset) -> laravel::Result<i64> {
    let query = match dataset.table {
        Table::Places => {
            db::query!("SELECT count(*) FROM places WHERE kind = {dataset.name} AND retired_at IS NULL")
        }
        Table::Streets => db::query!("SELECT count(*) FROM streets WHERE retired_at IS NULL"),
        Table::Blocks => db::query!("SELECT count(*) FROM blocks"),
        Table::Intersections => db::query!("SELECT count(*) FROM intersections"),
    };

    Ok(query.scalar::<i64>().await?.unwrap_or(0))
}

/// Retire the rows that this import did not write. Clients store the ids of places and streets,
/// so those rows stay. No client stores the id of a block or an intersection.
async fn retire(dataset: &Dataset, import_id: i64) -> laravel::Result<i64> {
    let retired = match dataset.table {
        Table::Places => {
            db::query!(
                "UPDATE places SET retired_at = now()
                 WHERE kind = {dataset.name} AND import_id <> {import_id} AND retired_at IS NULL"
            )
            .update()
            .await?
        }
        Table::Streets => {
            db::query!("UPDATE streets SET retired_at = now() WHERE import_id <> {import_id} AND retired_at IS NULL")
                .update()
                .await?
        }
        Table::Blocks => {
            db::query!("DELETE FROM blocks WHERE import_id <> {import_id}")
                .delete()
                .await?
        }
        Table::Intersections => {
            db::query!("DELETE FROM intersections WHERE import_id <> {import_id}")
                .delete()
                .await?
        }
    };

    Ok(retired as i64)
}

/// Add the words of the names to `search_terms`, where the name search finds the words near a wrong one.
async fn remember_words(dataset: &Dataset) -> laravel::Result<()> {
    let query = match dataset.table {
        Table::Places => db::query!(
            "INSERT INTO search_terms (word)
             SELECT DISTINCT word FROM places, regexp_split_to_table(name_norm, '[^a-z0-9]+') AS word
             WHERE kind = {dataset.name} AND length(word) >= 3
             ON CONFLICT DO NOTHING"
        ),
        Table::Streets => db::query!(
            "INSERT INTO search_terms (word)
             SELECT DISTINCT word FROM streets, regexp_split_to_table(name_norm, '[^a-z0-9]+') AS word
             WHERE length(word) >= 3
             ON CONFLICT DO NOTHING"
        ),
        Table::Blocks | Table::Intersections => return Ok(()),
    };

    query.insert().await?;

    Ok(())
}

async fn analyze(table: Table) -> laravel::Result<()> {
    let query = match table {
        Table::Places => db::query!("ANALYZE places"),
        Table::Streets => db::query!("ANALYZE streets"),
        Table::Blocks => db::query!("ANALYZE blocks"),
        Table::Intersections => db::query!("ANALYZE intersections"),
    };

    query.statement().await?;

    Ok(())
}

async fn remove(file: &Path) -> std::io::Result<()> {
    match fs::remove_file(file).await {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}
