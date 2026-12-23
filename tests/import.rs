use std::path::{Path, PathBuf};

use app::actions::import::{self, DATASETS, Dataset, Outcome};
use laravel::db;
use laravel::http::client::{self, FakeResponse, HttpFake, Request};
use laravel::testing::prelude::*;

const PROVINCIAS: &str = include_str!("fixtures/provincias.ndjson");
const LOCALIDADES: &str = include_str!("fixtures/localidades.ndjson");
const CALLES: &str = include_str!("fixtures/calles.ndjson");
const CUADRAS: &str = include_str!("fixtures/cuadras.ndjson");
const INTERSECCIONES: &str = include_str!("fixtures/intersecciones.ndjson");

#[laravel::test]
async fn bulk_files_land_in_their_tables(app: Application) -> laravel::Result<()> {
    let dir = workdir("tables");
    let datasets = ["provincias", "localidades", "calles", "cuadras", "intersecciones"].map(dataset);
    let _http = client::fake()
        .with("georef/provincias.ndjson", bulk_file("v1", PROVINCIAS))
        .with("georef/localidades.ndjson", bulk_file("v1", LOCALIDADES))
        .with("georef/calles.ndjson", bulk_file("v1", CALLES))
        .with("georef/cuadras.ndjson", bulk_file("v1", CUADRAS))
        .with("georef/intersecciones.ndjson", bulk_file("v1", INTERSECCIONES))
        .prevent_stray_requests();

    // the block without a geometry is skipped
    let loaded = [
        done("13.0.0", 2, 0, 0),
        done("13.0.0", 10, 0, 0),
        done("13.0.0", 3, 0, 0),
        done("13.0.0", 2, 1, 0),
        done("13.0.0", 2, 0, 0),
    ];

    for (dataset, loaded) in datasets.iter().zip(&loaded) {
        assert_eq!(&import::run(dataset, &dir, false).await?, loaded);
        assert!(!dir.join(format!("{}.ndjson", dataset.name)).exists());
    }

    app.assert_database_has(
        "places",
        json!({
            "kind": "provincias", "id": "02", "name": "Ciudad Autónoma de Buenos Aires",
            "name_norm": "ciudad autonoma de buenos aires", "category": "Ciudad Autónoma", "province_id": "02",
            "department_id": null, "retired_at": null,
        }),
    )
    .await;
    app.assert_database_has(
        "places",
        json!({
            "kind": "localidades", "id": "30008050", "name_norm": "hocker", "category": "Localidad simple",
            "province_id": "30", "department_id": "30008", "local_government_id": "309015",
            "census_locality_id": "30008050", "outline": null,
        }),
    )
    .await;
    app.assert_database_has(
        "places",
        json!({ "id": "0200701001", "name_norm": "constitucion", "local_government_id": null }),
    )
    .await;
    app.assert_database_has(
        "streets",
        json!({
            "id": "062520100103600", "name": "CALLE SN", "name_norm": "calle sn", "category": "CALLE",
            "province_id": "06", "department_id": "06252", "census_locality_id": "06252010",
            "locality_id": "0625201001", "retired_at": null,
        }),
    )
    .await;
    app.assert_database_has(
        "streets",
        json!({ "id": "066440100000790", "locality_id": null, "geom": null }),
    )
    .await;
    app.assert_database_has(
        "blocks",
        json!({
            "id": "0200701001061300000001", "street_id": "020070100106130",
            "start_left": 2, "start_right": 1, "end_left": 100, "end_right": 99,
        }),
    )
    .await;
    app.assert_database_has(
        "intersections",
        json!({
            "id": "020070100106130-020070100101500-01",
            "street_a_id": "020070100106130", "street_b_id": "020070100101500",
        }),
    )
    .await;

    // the polygon of entre rios has a spike and the load repairs it into a polygon. the multipoint
    // of norquinco becomes a point. only an area has an outline
    let shapes = db::query!(
        "SELECT concat_ws(' ', id, GeometryType(geom), ST_IsValid(geom), ST_SRID(geom), ST_Dimension(outline))
         FROM places WHERE id IN ('02', '30', '30008050', '62056030') ORDER BY id"
    )
    .select_as::<String>()
    .await?;
    assert_eq!(
        shapes,
        [
            "02 MULTIPOLYGON t 4326 2",
            "30 POLYGON t 4326 2",
            "30008050 POINT t 4326",
            "62056030 POINT t 4326"
        ]
    );

    let lines = db::query!(
        "SELECT concat_ws(' ',
             (SELECT GeometryType(geom) FROM streets WHERE id = '062520100103600'),
             (SELECT GeometryType(geom) FROM blocks WHERE id = '0200701001061300000001'),
             (SELECT GeometryType(geom) FROM intersections WHERE id = '020070100106130-020070100101500-01'),
             (SELECT count(*) FROM places WHERE doc->'geometria' IS NOT NULL OR doc->>'id' <> id),
             (SELECT doc->'provincia'->>'nombre' FROM streets WHERE id = '062520100103600'))"
    )
    .scalar::<String>()
    .await?;
    assert_eq!(
        lines.as_deref(),
        Some("MULTILINESTRING MULTILINESTRING POINT 0 Buenos Aires")
    );

    app.assert_database_count("blocks", 2).await;
    app.assert_database_has(
        "imports",
        json!({
            "dataset": "cuadras", "status": "done", "version": "13.0.0", "etag": "v1",
            "expected_rows": 3, "loaded_rows": 2, "error": null,
        }),
    )
    .await;

    for dataset in &datasets {
        assert_eq!(import::run(dataset, &dir, false).await?, Outcome::UpToDate);
    }

    // a second load of the same files changes no row
    let before = snapshot().await?;

    for (dataset, loaded) in datasets.iter().zip(&loaded) {
        assert_eq!(&import::run(dataset, &dir, true).await?, loaded);
    }

    assert_eq!(snapshot().await?, before);

    Ok(())
}

#[laravel::test]
async fn a_newer_file_retires_the_rows_it_dropped(app: Application) -> laravel::Result<()> {
    let dir = workdir("retire");
    let (localidades, cuadras) = (dataset("localidades"), dataset("cuadras"));

    let _v1 = client::fake()
        .with("georef/localidades.ndjson", bulk_file("v1", LOCALIDADES))
        .with("georef/cuadras.ndjson", bulk_file("v1", CUADRAS));
    import::run(&localidades, &dir, false).await?;
    import::run(&cuadras, &dir, false).await?;

    // 9 of 10 localities stay. the block file loses 1 of its 2 blocks, which needs --force
    let _v2 = client::fake()
        .with("georef/localidades.ndjson", bulk_file("v2", &bulk(LOCALIDADES, 9, 9)))
        .with("georef/cuadras.ndjson", bulk_file("v2", &bulk(CUADRAS, 1, 1)));
    assert_eq!(import::run(&localidades, &dir, false).await?, done("13.0.1", 9, 0, 1));
    assert_eq!(import::run(&cuadras, &dir, true).await?, done("13.0.1", 1, 0, 1));

    assert_eq!(retired_places().await?, ["0202101001"]);
    app.assert_database_count("places", 10).await;
    app.assert_database_count("blocks", 1).await;
    app.assert_database_missing("blocks", json!({ "id": "0200701001061300000002" }))
        .await;

    // a retired row is active again when a later file has it
    let _v3 = serve("localidades", "v3", LOCALIDADES);
    import::run(&localidades, &dir, false).await?;
    assert!(retired_places().await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn a_bad_file_fails_and_retires_nothing(app: Application) -> laravel::Result<()> {
    let dir = workdir("bad");
    let localidades = dataset("localidades");

    let _v1 = serve("localidades", "v1", LOCALIDADES);
    import::run(&localidades, &dir, false).await?;

    // the metadata says 10 records, the file has 9
    let _cut = serve("localidades", "cut", &bulk(LOCALIDADES, 9, 10));
    let error = import::run(&localidades, &dir, false).await.unwrap_err();
    assert!(error.to_string().contains("9 records"), "{error}");
    app.assert_database_has(
        "imports",
        json!({ "dataset": "localidades", "etag": "cut", "status": "failed" }),
    )
    .await;
    assert!(retired_places().await?.is_empty());
    assert!(dir.join("localidades.ndjson").exists());

    // a file with half of the rows is refused without --force
    let _half = serve("localidades", "half", &bulk(LOCALIDADES, 5, 5));
    let error = import::run(&localidades, &dir, false).await.unwrap_err();
    assert!(error.to_string().contains("--force"), "{error}");
    assert!(retired_places().await?.is_empty());

    assert_eq!(import::run(&localidades, &dir, true).await?, done("13.0.1", 5, 0, 5));

    Ok(())
}

#[laravel::test]
async fn a_partial_download_resumes(_app: Application) -> laravel::Result<()> {
    let dir = workdir("resume");
    leave_partial_download(&dir).await?;

    let http = serve("localidades", "v1", LOCALIDADES);
    let outcome = import::run(&dataset("localidades"), &dir, false).await?;

    assert_eq!(outcome, done("13.0.0", 10, 0, 0));
    http.assert_sent(|request| request.has_header("range", "bytes=500-") && request.has_header("if-range", "v1"));
    http.assert_sent(|request| request.has_header("user-agent", "georef-api"));

    Ok(())
}

#[laravel::test]
async fn a_download_starts_again_when_the_server_ignores_the_range(_app: Application) -> laravel::Result<()> {
    let dir = workdir("restart");
    leave_partial_download(&dir).await?;

    // the whole file with a 200, whatever the request asks
    let whole_file = client::response()
        .header("etag", "v1")
        .header("content-length", &LOCALIDADES.len().to_string())
        .body(LOCALIDADES);
    let _http = client::fake().with("georef/localidades.ndjson", whole_file);
    let outcome = import::run(&dataset("localidades"), &dir, false).await?;

    assert_eq!(outcome, done("13.0.0", 10, 0, 0));

    Ok(())
}

#[laravel::test]
async fn the_command_refuses_an_unknown_dataset(app: Application) {
    app.command("georef:import --only=provincias,barrios")
        .await
        .assert_failed()
        .assert_error_output_contains("Unknown dataset `barrios`");
}

#[laravel::test]
async fn the_command_refuses_to_run_beside_another_import(app: Application) -> laravel::Result<()> {
    let http = client::fake().prevent_stray_requests();

    db::query!("INSERT INTO imports (dataset, status) VALUES ('calles', 'running')")
        .insert()
        .await?;

    app.command("georef:import")
        .await
        .assert_failed()
        .assert_error_output_contains("An import is running");
    http.assert_nothing_sent();

    Ok(())
}

/// Two towns side by side, in two departments. Georef files every street under the west one.
#[laravel::test]
async fn a_street_goes_to_the_town_that_holds_it(_app: Application) -> laravel::Result<()> {
    let dir = workdir("towns");
    let town = |id: &str, name: &str, west: i32, east: i32| {
        json!({
            "id": id, "nombre": name, "provincia": { "id": "06" }, "departamento": { "id": id[..5], "nombre": name },
            "geometria": { "type": "Polygon", "coordinates":
                [[[west, -37], [east, -37], [east, -36], [west, -36], [west, -37]]] },
        })
    };
    let street = |id: &str, from: f64, to: f64| {
        json!({
            "id": id, "nombre": id, "provincia": { "id": "06" }, "departamento": { "id": "06001", "nombre": "Oeste" },
            "localidad_censal": { "id": "06001010", "nombre": "Oeste" },
            "geometria": { "type": "MultiLineString", "coordinates": [[[from, -36.5], [to, -36.5]]] },
        })
    };
    let towns = [town("06001010", "Oeste", -62, -61), town("06002010", "Este", -61, -60)];
    let streets = [
        street("in the west", -61.8, -61.7),
        street("in the east", -60.8, -60.7),
        street("in both, more in the east", -61.1, -60.2),
        street("in no town", -59.5, -59.4),
    ];
    let file = |records: &[serde_json::Value]| {
        let lines: Vec<String> = records.iter().map(ToString::to_string).collect();
        format!(
            "{{\"version\":\"13.0.0\",\"cantidad\":{}}}\n{}\n",
            lines.len(),
            lines.join("\n")
        )
    };
    let _http = client::fake()
        .with("georef/localidades_censales.ndjson", bulk_file("v1", &file(&towns)))
        .with("georef/calles.ndjson", bulk_file("v1", &file(&streets)))
        .prevent_stray_requests();

    import::run(&dataset("localidades_censales"), &dir, false).await?;
    import::run(&dataset("calles"), &dir, false).await?;

    let located = db::query!(
        "SELECT concat_ws(' | ', view.id, view.department_id, view.census_locality_id,
                          view.doc->'departamento'->>'nombre', view.doc->'localidad_censal'->>'nombre',
                          street.doc->'localidad_censal'->>'nombre')
         FROM located_streets view JOIN streets street ON street.id = view.id ORDER BY view.id"
    )
    .select_as::<String>()
    .await?;
    assert_eq!(
        located,
        [
            "in both, more in the east | 06001 | 06001010 | Oeste | Oeste | Oeste",
            "in no town | 06001 | 06001010 | Oeste | Oeste | Oeste",
            "in the east | 06002 | 06002010 | Este | Este | Oeste",
            "in the west | 06001 | 06001010 | Oeste | Oeste | Oeste",
        ]
    );

    Ok(())
}

#[laravel::test]
async fn a_failed_dataset_does_not_stop_the_next(app: Application) {
    let _http = client::fake().with("georef/*", 503);

    app.command("georef:import --only=provincias,calles")
        .await
        .assert_failed()
        .assert_error_output_contains("provincias: failed")
        .assert_error_output_contains("calles: failed");
}

fn dataset(name: &str) -> Dataset {
    *DATASETS
        .iter()
        .find(|dataset| dataset.name == name)
        .expect("a georef dataset")
}

fn done(version: &str, rows: i64, skipped: i64, retired: i64) -> Outcome {
    Outcome::Done {
        version: version.to_owned(),
        rows,
        skipped,
        retired,
    }
}

/// A folder for the downloads of one test. A file that an earlier test run left there is not reused,
/// because the test database has no import of it.
fn workdir(test: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join("import").join(test)
}

/// The state after a run that got the first 500 bytes of the `v1` file of localidades.
async fn leave_partial_download(dir: &Path) -> laravel::Result<()> {
    db::query!("INSERT INTO imports (dataset, etag, status) VALUES ('localidades', 'v1', 'failed')")
        .insert()
        .await?;
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join("localidades.ndjson.part"), &LOCALIDADES.as_bytes()[..500])?;

    Ok(())
}

fn serve(dataset: &str, etag: &str, file: &str) -> HttpFake {
    client::fake()
        .with(&format!("georef/{dataset}.ndjson"), bulk_file(etag, file))
        .prevent_stray_requests()
}

/// The answer of the bulk file server to HEAD and GET. A range request gets the rest of the file.
fn bulk_file(etag: &str, file: &str) -> impl Fn(&Request) -> FakeResponse + Send + Sync + 'static {
    let (etag, file) = (etag.to_owned(), file.as_bytes().to_vec());

    move |request: &Request| {
        let from = request.header("range").map_or(0, |range| {
            range
                .trim_matches(|character: char| !character.is_ascii_digit())
                .parse()
                .expect("a range from an offset")
        });

        client::response()
            .status(if from > 0 { 206 } else { 200 })
            .header("etag", &etag)
            .header("content-length", &file.len().to_string())
            .body(file[from..].to_vec())
    }
}

/// A new version of a fixture: its first `records` records under a metadata line that says `cantidad`.
fn bulk(fixture: &str, records: usize, cantidad: usize) -> String {
    let records: Vec<&str> = fixture.lines().skip(1).take(records).collect();

    format!(
        "{{\"version\":\"13.0.1\",\"cantidad\":{cantidad}}}\n{}\n",
        records.join("\n")
    )
}

async fn retired_places() -> laravel::Result<Vec<String>> {
    db::query!("SELECT id FROM places WHERE retired_at IS NOT NULL ORDER BY id")
        .select_as::<String>()
        .await
}

/// Every row of the four tables without its import id.
async fn snapshot() -> laravel::Result<Option<String>> {
    db::query!(
        "SELECT concat(
             (SELECT string_agg((to_jsonb(entry) - 'import_id')::text, '' ORDER BY kind, id) FROM places AS entry),
             (SELECT string_agg((to_jsonb(entry) - 'import_id')::text, '' ORDER BY id) FROM streets AS entry),
             (SELECT string_agg((to_jsonb(entry) - 'import_id')::text, '' ORDER BY id) FROM blocks AS entry),
             (SELECT string_agg((to_jsonb(entry) - 'import_id')::text, '' ORDER BY id) FROM intersections AS entry))"
    )
    .scalar::<String>()
    .await
}
