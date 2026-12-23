use laravel::db::{self, Transaction};

// georef files the streets of some cities under a neighbor town. the import puts the right ids in the columns of
// `streets` and leaves `doc` as it came. this view gives `doc` with the names of those ids, so the api reads it.
pub async fn migrate(_tx: &mut Transaction<'_>) -> laravel::Result<()> {
    db::query!(
        "CREATE VIEW located_streets AS
         SELECT street.id, street.name, street.name_norm, street.category, street.province_id, street.department_id,
                street.census_locality_id, street.locality_id, street.geom, street.import_id, street.retired_at,
                CASE WHEN street.census_locality_id IS NOT DISTINCT FROM street.doc->'localidad_censal'->>'id'
                     THEN street.doc
                     ELSE street.doc || (
                         SELECT jsonb_build_object(
                             'departamento', town.doc->'departamento',
                             'localidad_censal', jsonb_build_object('id', town.id, 'nombre', town.name)
                         )
                         FROM places town
                         WHERE town.kind = 'localidades_censales' AND town.id = street.census_locality_id
                     ) END AS doc
         FROM streets street"
    )
    .unprepared()
    .await?;

    Ok(())
}
