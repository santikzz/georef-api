use laravel::db::{self, Transaction};

// the name search of the official api: a text finds the names that have all its words in any order, a synonym
// counts as its word ("avenida" finds "AV", the list is the official `sinonimos-nombres.txt` and a few short
// forms of the data), and stop words do not count. `words` holds the words of each name for that search.
pub async fn migrate(_tx: &mut Transaction<'_>) -> laravel::Result<()> {
    db::query!(
        "CREATE EXTENSION IF NOT EXISTS fuzzystrmatch;

         -- the words of a name without stop words, each synonym as its full word: 'av gral paz' gives 'avenida general paz'.
         -- the text must be lower case and without accents, as `name_norm` is
         CREATE FUNCTION search_fold(name text) RETURNS text LANGUAGE sql IMMUTABLE PARALLEL SAFE AS $fold$
             SELECT coalesce(string_agg(coalesce(synonym.word, part.word), ' ' ORDER BY part.at), '')
             FROM regexp_split_to_table(
                      replace(replace(replace(replace(replace(replace(replace(replace(
                          ' ' || regexp_replace(name, '[^a-z0-9]+', ' ', 'g') || ' ',
                          ' capital federal ', ' caba '), ' distrito federal ', ' caba '), ' c a b a ', ' caba '),
                          ' bs as ', ' ba '), ' e rios ', ' er '), ' s cruz ', ' sc '), ' r negro ', ' rn '),
                          ' la linda ', ' salta '),
                      ' '
                  ) WITH ORDINALITY AS part(word, at)
             LEFT JOIN (VALUES
                      ('acc', 'acceso'), ('agrim', 'agrimensor'), ('agte', 'agente'), ('alfz', 'alferez'),
                      ('almte', 'almirante'), ('arq', 'arquitecto'), ('au', 'autopista'), ('aut', 'autopista'),
                      ('av', 'avenida'), ('avda', 'avenida'), ('b', 'barrio'), ('ba', 'buenos aires'),
                      ('bo', 'barrio'), ('bom', 'bombero'), ('brig', 'brigadier'), ('bsas', 'buenos aires'),
                      ('bv', 'boulevard'), ('ca', 'catamarca'), ('caba', 'ciudad autonoma buenos aires'), ('cap', 'capitan'),
                      ('cb', 'cordoba'), ('cba', 'cordoba'), ('cbo', 'cabo'), ('cdad', 'ciudad'),
                      ('ch', 'chaco'), ('circ', 'circunvalacion'), ('cjal', 'concejal'), ('cjon', 'callejon'),
                      ('cmte', 'comandante'), ('cnal', 'cardenal'), ('cnel', 'coronel'), ('cnl', 'coronel'),
                      ('cno', 'camino'), ('colec', 'colectora'), ('comis', 'comisaria'), ('comod', 'comodoro'),
                      ('conte', 'contraalmirante'), ('cort', 'cortada'), ('cque', 'cacique'), ('cr', 'corrientes'),
                      ('crio', 'comisario'), ('ct', 'chubut'), ('ctes', 'corrientes'), ('dep', 'departamento'),
                      ('depto', 'departamento'), ('diag', 'diagonal'), ('dip', 'diputado'), ('dir', 'director'),
                      ('docte', 'docente'), ('dr', 'doctor'), ('dto', 'departamento'), ('emb', 'embajadora'),
                      ('embajador', 'embajadora'), ('emp', 'empalme'), ('enf', 'enfermera'), ('enfermero', 'enfermera'),
                      ('er', 'entre rios'), ('escr', 'escribana'), ('escribano', 'escribana'), ('etal', 'estatal'),
                      ('fgo', 'fuego'), ('flia', 'familia'), ('fo', 'formosa'), ('fsa', 'formosa'),
                      ('gdor', 'gobernador'), ('gend', 'gendarme'), ('gral', 'general'), ('grl', 'general'),
                      ('hna', 'hermana'), ('hno', 'hermano'), ('igr', 'ingeniero'), ('ind', 'industrial'),
                      ('ing', 'ingeniero'), ('insp', 'inspector'), ('int', 'intendente'), ('jy', 'jujuy'),
                      ('km', 'kilometro'), ('ldor', 'libertador'), ('lic', 'licenciado'), ('lp', 'pampa'),
                      ('lr', 'rioja'), ('manz', 'manzana'), ('mcal', 'mariscal'), ('mec', 'mecanico'),
                      ('mi', 'misiones'), ('mil', 'militar'), ('mnes', 'misiones'), ('mons', 'monsenor'),
                      ('mro', 'misionero'), ('mstra', 'maestra'), ('mstro', 'maestro'), ('mtro', 'ministro'),
                      ('mz', 'mendoza'), ('mza', 'mendoza'), ('nac', 'nacional'), ('nav', 'navio'),
                      ('nq', 'neuquen'), ('nqn', 'neuquen'), ('ntra', 'nuestra'), ('pas', 'pasillo'),
                      ('pbro', 'presbitero'), ('pcda', 'picada'), ('pcia', 'provincia'), ('pcial', 'provincial'),
                      ('peat', 'peatonal'), ('pje', 'pasaje'), ('pnero', 'pionero'), ('pneros', 'pioneros'),
                      ('ppal', 'principal'), ('pres', 'presidencia'), ('presidente', 'presidencia'), ('pro', 'primero'),
                      ('prof', 'profesora'), ('profesor', 'profesora'), ('prol', 'prolongacion'), ('prov', 'provincial'),
                      ('pt', 'puerto'), ('pte', 'presidencia'), ('rca', 'republica'), ('rep', 'republica'),
                      ('rev', 'reverendo'), ('rgto', 'regimiento'), ('rja', 'rioja'), ('rn', 'rio negro'),
                      ('sa', 'salta'), ('sc', 'santa cruz'), ('scrio', 'subcomisario'), ('sdor', 'senador'),
                      ('sdora', 'senadora'), ('se', 'santiago estero'), ('sf', 'santa fe'), ('sgo', 'santiago'),
                      ('sgt', 'sargento'), ('sgto', 'sargento'), ('sj', 'san juan'), ('sl', 'san luis'),
                      ('sold', 'soldado'), ('sta', 'santa'), ('stgo', 'santiago'), ('sto', 'santo'),
                      ('subof', 'suboficial'), ('tcm', 'tucuman'), ('tcman', 'tucuman'), ('tcnl', 'tenientecoronel'),
                      ('tdf', 'tierra fuego'), ('tf', 'tierra fuego'), ('tgrl', 'tenientegeneral'), ('trab', 'trabajador'),
                      ('trabs', 'trabajadores'), ('tte', 'teniente'), ('tu', 'tucuman'), ('vcinas', 'vecinalistas'),
                      ('vcomod', 'vicecomodoro'), ('vec', 'vecina')
                  ) AS synonym(variant, word) ON synonym.variant = part.word
             WHERE part.word <> '' AND part.word NOT IN ('la', 'las', 'el', 'los', 'de', 'del', 'y', 'e', 'lo', 'al')
         $fold$;

         -- the words of a name and their synonyms
         CREATE FUNCTION search_words(name text) RETURNS tsvector LANGUAGE sql IMMUTABLE PARALLEL SAFE AS $words$
             SELECT to_tsvector('simple', regexp_replace(name, '[^a-z0-9]+', ' ', 'g') || ' ' || search_fold(name))
         $words$;

         -- every word of the text, the last one as the start of a word
         CREATE FUNCTION search_query(name text) RETURNS tsquery LANGUAGE sql IMMUTABLE PARALLEL SAFE AS $query$
             SELECT to_tsquery('simple', replace(nullif(search_fold(name), ''), ' ', ' & ') || ':*')
         $query$;

         -- the words of the names, to find the words near a wrong one
         CREATE TABLE search_terms (word text PRIMARY KEY);

         -- as search_query, and a word can have wrong letters: one in a word of four letters or more, two in a word of
         -- eight or more, as in the official api. it never takes salta for santa, also as there
         CREATE FUNCTION search_query_fuzzy(name text) RETURNS tsquery LANGUAGE sql STABLE PARALLEL SAFE AS $fuzzy$
             SELECT to_tsquery('simple', string_agg('(' || part.word || ':*' || coalesce(' | ' || near.words, '') || ')', ' & '))
             FROM regexp_split_to_table(nullif(search_fold(name), ''), ' ') AS part(word)
             CROSS JOIN LATERAL (
                 SELECT CASE WHEN length(part.word) < 4 THEN 0 WHEN length(part.word) < 8 THEN 1 ELSE 2 END AS edits
             ) AS allowed
             LEFT JOIN LATERAL (
                 SELECT string_agg(nearest.word, ' | ') AS words
                 FROM (
                     SELECT term.word
                     FROM search_terms term
                     WHERE allowed.edits > 0
                       AND length(term.word) BETWEEN length(part.word) - allowed.edits AND length(part.word) + allowed.edits
                       AND levenshtein_less_equal(term.word, part.word, allowed.edits) <= allowed.edits
                       AND NOT (part.word IN ('salta', 'santa') AND term.word IN ('salta', 'santa'))
                     ORDER BY levenshtein(term.word, part.word), term.word
                     LIMIT 50
                 ) AS nearest
             ) AS near ON true
         $fuzzy$;

         ALTER TABLE streets ADD COLUMN words tsvector GENERATED ALWAYS AS (search_words(name_norm)) STORED;
         ALTER TABLE places ADD COLUMN words tsvector GENERATED ALWAYS AS (search_words(name_norm)) STORED;
         CREATE INDEX streets_words_index ON streets USING gin (words);
         CREATE INDEX places_words_index ON places USING gin (words);

         INSERT INTO search_terms (word)
         SELECT word FROM streets, regexp_split_to_table(name_norm, '[^a-z0-9]+') AS word WHERE length(word) >= 3
         UNION
         SELECT word FROM places, regexp_split_to_table(name_norm, '[^a-z0-9]+') AS word WHERE length(word) >= 3;

         -- a street that the import moved to another town has no `localidad`: the one of georef is in the wrong town
         CREATE OR REPLACE VIEW located_streets AS
         SELECT street.id, street.name, street.name_norm, street.category, street.province_id, street.department_id,
                street.census_locality_id,
                CASE WHEN moved.away THEN NULL ELSE street.locality_id END AS locality_id,
                street.geom, street.import_id, street.retired_at,
                CASE WHEN moved.away
                     THEN street.doc || (
                         SELECT jsonb_build_object(
                             'departamento', town.doc->'departamento',
                             'localidad_censal', jsonb_build_object('id', town.id, 'nombre', town.name),
                             'localidad', jsonb_build_object('id', NULL, 'nombre', NULL)
                         )
                         FROM places town
                         WHERE town.kind = 'localidades_censales' AND town.id = street.census_locality_id
                     )
                     ELSE street.doc END AS doc,
                street.words
         FROM streets street
         CROSS JOIN LATERAL (
             SELECT street.census_locality_id IS DISTINCT FROM street.doc->'localidad_censal'->>'id' AS away
         ) AS moved;"
    )
    .unprepared()
    .await?;

    Ok(())
}
