use laravel::db::{self, Transaction};

// one table for the six place datasets of georef: their records share a shape
// (id, nombre, parent ids, centroid, geometry). `doc` holds the georef record
// without its geometry, so the api answers in the shape of the official api.
// georef changes ids between versions: a row that a new version drops gets
// `retired_at` and stays, so an id that a client stored still resolves.
pub async fn migrate(_tx: &mut Transaction<'_>) -> laravel::Result<()> {
    db::query!(
        "CREATE EXTENSION IF NOT EXISTS postgis;
         CREATE EXTENSION IF NOT EXISTS pg_trgm;
         CREATE EXTENSION IF NOT EXISTS unaccent;

         CREATE TABLE imports (
             id bigserial PRIMARY KEY,
             dataset text NOT NULL,
             version text,
             etag text,
             expected_rows integer,
             loaded_rows integer,
             status text NOT NULL,
             error text,
             started_at timestamptz NOT NULL DEFAULT now(),
             finished_at timestamptz
         );
         CREATE INDEX imports_dataset_index ON imports (dataset, id DESC);

         CREATE TABLE places (
             kind text NOT NULL,
             id text NOT NULL,
             name text NOT NULL,
             name_norm text NOT NULL,
             category text,
             province_id text,
             department_id text,
             local_government_id text,
             census_locality_id text,
             geom geometry(Geometry, 4326),
             outline geometry(Geometry, 4326),
             doc jsonb NOT NULL,
             import_id bigint NOT NULL,
             retired_at timestamptz,
             PRIMARY KEY (kind, id)
         );
         CREATE INDEX places_name_norm_index ON places USING gin (name_norm gin_trgm_ops);
         CREATE INDEX places_geom_index ON places USING gist (geom);
         CREATE INDEX places_province_index ON places (kind, province_id, department_id);
         CREATE INDEX places_census_locality_index ON places (kind, census_locality_id);

         CREATE TABLE streets (
             id text PRIMARY KEY,
             name text NOT NULL,
             name_norm text NOT NULL,
             category text,
             province_id text,
             department_id text,
             census_locality_id text,
             locality_id text,
             geom geometry(Geometry, 4326),
             doc jsonb NOT NULL,
             import_id bigint NOT NULL,
             retired_at timestamptz
         );
         CREATE INDEX streets_name_norm_index ON streets USING gin (name_norm gin_trgm_ops);
         CREATE INDEX streets_census_locality_index ON streets (census_locality_id, name_norm);
         CREATE INDEX streets_department_index ON streets (department_id);
         CREATE INDEX streets_locality_index ON streets (locality_id);

         CREATE TABLE blocks (
             id text PRIMARY KEY,
             street_id text NOT NULL,
             start_left integer NOT NULL,
             start_right integer NOT NULL,
             end_left integer NOT NULL,
             end_right integer NOT NULL,
             geom geometry(Geometry, 4326) NOT NULL,
             import_id bigint NOT NULL
         );
         CREATE INDEX blocks_street_index ON blocks (street_id);
         CREATE INDEX blocks_geom_index ON blocks USING gist (geom);

         CREATE TABLE intersections (
             id text PRIMARY KEY,
             street_a_id text NOT NULL,
             street_b_id text NOT NULL,
             geom geometry(Geometry, 4326) NOT NULL,
             import_id bigint NOT NULL
         );
         CREATE INDEX intersections_street_a_index ON intersections (street_a_id);
         CREATE INDEX intersections_street_b_index ON intersections (street_b_id);"
    )
    .unprepared()
    .await?;

    Ok(())
}
