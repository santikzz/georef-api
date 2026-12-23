use laravel::db::{self, Builder, Condition, Raw, col};
use serde::Deserialize;
use serde_json::{Value, json};

/// the lists of the georef api. six of them are kinds of the `places` table, `Calles` is the `located_streets` view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Entity {
    Provincias,
    Departamentos,
    #[serde(alias = "gobiernos-locales")]
    Municipios,
    LocalidadesCensales,
    Asentamientos,
    Localidades,
    Calles,
}

/// the lengths that the ids of an entity can have. a shorter id gets zeros on its left, as in the official api.
#[derive(Clone, Copy, Debug)]
pub struct IdShape {
    pub lengths: &'static [usize],
    pub numeric: bool,
}

/// a filter of a list by the place that contains its rows.
#[derive(Debug)]
pub struct Parent {
    pub param: &'static str,
    pub id: IdShape,
    column: &'static str,
    kind: &'static str,
}

/// the value of a parent filter: ids, or the name of the parent place.
#[derive(Clone, Debug)]
pub enum Reference {
    Ids(Vec<String>),
    Name(String),
}

/// the fields that `campos` can select. each set includes the sets before it.
#[derive(Clone, Copy, Debug)]
pub struct FieldSets {
    pub basic: &'static [&'static str],
    pub standard: &'static [&'static str],
    pub complete: &'static [&'static str],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Id,
    Name,
}

#[derive(Clone, Debug, Default)]
pub struct Search {
    pub ids: Option<Vec<String>>,
    pub name: Option<String>,
    pub exact: bool,
    pub category: Option<String>,
    pub parents: Vec<(&'static Parent, Reference)>,
    pub order: Option<Order>,
}

pub const PROVINCIA: Parent = Parent {
    param: "provincia",
    id: IdShape::numeric(&[2]),
    column: "province_id",
    kind: "provincias",
};

pub const DEPARTAMENTO: Parent = Parent {
    param: "departamento",
    id: IdShape::numeric(&[5]),
    column: "department_id",
    kind: "departamentos",
};

pub const MUNICIPIO: Parent = Parent {
    param: "municipio",
    id: IdShape::numeric(&[6]),
    column: "local_government_id",
    kind: "gobiernos_locales",
};

pub const LOCALIDAD_CENSAL: Parent = Parent {
    param: "localidad_censal",
    id: IdShape::numeric(&[8]),
    column: "census_locality_id",
    kind: "localidades_censales",
};

pub const LOCALIDAD: Parent = Parent {
    param: "localidad",
    id: IdShape::numeric(&[8, 10]),
    column: "locality_id",
    kind: "localidades",
};

impl Entity {
    /// the key of the list in a response.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Provincias => "provincias",
            Self::Departamentos => "departamentos",
            Self::Municipios => "municipios",
            Self::LocalidadesCensales => "localidades_censales",
            Self::Asentamientos => "asentamientos",
            Self::Localidades => "localidades",
            Self::Calles => "calles",
        }
    }

    pub const fn id(self) -> IdShape {
        match self {
            Self::Provincias => PROVINCIA.id,
            Self::Departamentos => DEPARTAMENTO.id,
            Self::Municipios => MUNICIPIO.id,
            Self::LocalidadesCensales => LOCALIDAD_CENSAL.id,
            Self::Asentamientos => IdShape {
                lengths: &[8, 10],
                numeric: false,
            },
            Self::Localidades => LOCALIDAD.id,
            // the official source says 13: the ids of the current data have 15 digits
            Self::Calles => IdShape::numeric(&[15]),
        }
    }

    pub const fn parents(self) -> &'static [Parent] {
        match self {
            Self::Provincias => &[],
            Self::Departamentos | Self::Municipios => &[PROVINCIA],
            Self::LocalidadesCensales => &[PROVINCIA, DEPARTAMENTO, MUNICIPIO],
            Self::Asentamientos | Self::Localidades => &[PROVINCIA, DEPARTAMENTO, MUNICIPIO, LOCALIDAD_CENSAL],
            Self::Calles => &[PROVINCIA, DEPARTAMENTO, LOCALIDAD_CENSAL, LOCALIDAD],
        }
    }

    /// the official api gives all the provinces when a request has no `max`.
    pub const fn default_max(self) -> u64 {
        match self {
            Self::Provincias => 24,
            _ => 10,
        }
    }

    /// the field sets of the official `params.py`. `localidad` of a street is not in the official sets: the
    /// current data has it.
    pub const fn fields(self) -> FieldSets {
        let (standard, complete): (&[&str], &[&str]) = match self {
            Self::Provincias => (
                &["centroide.lat", "centroide.lon"],
                &["fuente", "nombre_completo", "iso_id", "iso_nombre", "categoria"],
            ),
            Self::Departamentos | Self::Municipios => (
                &["centroide.lat", "centroide.lon", "provincia.id", "provincia.nombre"],
                &["fuente", "provincia.interseccion", "nombre_completo", "categoria"],
            ),
            Self::LocalidadesCensales => (
                &[
                    "centroide.lat",
                    "centroide.lon",
                    "provincia.id",
                    "provincia.nombre",
                    "departamento.id",
                    "departamento.nombre",
                    "municipio.id",
                    "municipio.nombre",
                    "gobierno_local.id",
                    "gobierno_local.nombre",
                    "categoria",
                    "funcion",
                ],
                &["fuente"],
            ),
            Self::Asentamientos | Self::Localidades => (
                &[
                    "centroide.lat",
                    "centroide.lon",
                    "provincia.id",
                    "provincia.nombre",
                    "departamento.id",
                    "departamento.nombre",
                    "municipio.id",
                    "municipio.nombre",
                    "gobierno_local.id",
                    "gobierno_local.nombre",
                    "localidad_censal.id",
                    "localidad_censal.nombre",
                    "categoria",
                ],
                &["fuente"],
            ),
            Self::Calles => (
                &[
                    "altura.inicio.derecha",
                    "altura.inicio.izquierda",
                    "altura.fin.derecha",
                    "altura.fin.izquierda",
                    "provincia.id",
                    "provincia.nombre",
                    "departamento.id",
                    "departamento.nombre",
                    "localidad_censal.id",
                    "localidad_censal.nombre",
                    "localidad.id",
                    "localidad.nombre",
                    "nomenclatura",
                    "categoria",
                ],
                &["fuente"],
            ),
        };

        FieldSets {
            basic: &["id", "nombre"],
            standard,
            complete,
        }
    }

    /// one page of the records that match the search, and the count of all the records that match.
    pub async fn list(self, search: &Search, limit: u64, offset: u64) -> laravel::Result<(Vec<Value>, u64)> {
        let (rows, total) = self.found(search).await?;

        let docs: Vec<Value> = ordered(rows, search).limit(limit).offset(offset).pluck("doc").await?;

        Ok((docs.into_iter().map(|doc| self.record(doc)).collect(), total))
    }

    /// the ids of the first rows that match the search, best match first.
    pub async fn ids(self, search: &Search, limit: u64) -> laravel::Result<Vec<String>> {
        let (rows, _) = self.found(search).await?;

        ordered(rows, search).limit(limit).pluck("id").await
    }

    /// a GeoJSON feature of one record, or `None` when no row has the id. the outline is the simplified
    /// geometry of a polygon. a point or a street has only its full geometry.
    pub async fn feature(self, id: &str, full: bool) -> laravel::Result<Option<Value>> {
        let row = match self.kind() {
            Some(kind) => {
                db::query!(
                    "SELECT doc, ST_AsGeoJSON(CASE WHEN {full} THEN geom ELSE COALESCE(outline, geom) END)::jsonb
                     FROM places
                     WHERE kind = {kind} AND id = {id}"
                )
                .select_one_as::<(Value, Option<Value>)>()
                .await?
            }
            None => {
                db::query!("SELECT doc, ST_AsGeoJSON(geom)::jsonb FROM located_streets WHERE id = {id}")
                    .select_one_as::<(Value, Option<Value>)>()
                    .await?
            }
        };

        Ok(row.map(|(doc, geometry)| {
            json!({
                "type": "Feature",
                "geometry": geometry,
                "properties": self.record(doc),
            })
        }))
    }

    const fn kind(self) -> Option<&'static str> {
        match self {
            Self::Provincias => Some("provincias"),
            Self::Departamentos => Some("departamentos"),
            Self::Municipios => Some("gobiernos_locales"),
            Self::LocalidadesCensales => Some("localidades_censales"),
            Self::Asentamientos => Some("asentamientos"),
            Self::Localidades => Some("localidades"),
            Self::Calles => None,
        }
    }

    /// the rows that match the search, and their count. a name finds the rows whose name contains it or has all
    /// its words. when no row does, it finds the rows with a similar name, so a small typo still gives results.
    /// the official api adds the similar names to every answer: here an exact answer stays free of them.
    // ponytail: a similar-name search reads many rows when the text shares its start with common names
    // ("calao" and "CALLE ..."): about 0.3 s on 333,800 streets. drop `similar` there if typo searches get slow.
    async fn found(self, search: &Search) -> laravel::Result<(Builder, u64)> {
        let rows = self.matching(search, false);
        let total = rows.count().await?;

        if total > 0 || search.exact || search.name.is_none() {
            return Ok((rows, total));
        }

        let rows = self.matching(search, true);
        let total = rows.count().await?;

        Ok((rows, total))
    }

    fn matching(self, search: &Search, similar_name: bool) -> Builder {
        let rows = match self.kind() {
            Some(kind) => db::table("places").filter(col("kind").eq(kind)),
            None => db::table("located_streets"),
        };

        // a client can hold the id of a row that a later version of georef dropped
        let rows = match &search.ids {
            Some(ids) => rows.filter(col("id").is_in(ids)),
            None => rows.filter(col("retired_at").is_null()),
        };

        let rows = rows
            .when_some(search.name.as_deref(), |rows, name| {
                match (search.exact, similar_name) {
                    (true, _) => rows.filter(equal(name)),
                    (false, false) => rows.filter(containing(name) | words(name)),
                    (false, true) => rows.filter(similar(name) | near_words(name)),
                }
            })
            .when_some(search.category.as_deref(), |rows, category| {
                rows.filter(db::raw!("lower(category) = lower({category}::text)"))
            });

        search.parents.iter().fold(rows, |rows, (parent, reference)| {
            rows.filter(parent.contains(reference, search.exact))
        })
    }

    /// the record of the bulk file in the shape of the official api.
    fn record(self, mut doc: Value) -> Value {
        let Some(fields) = doc.as_object_mut() else {
            return doc;
        };

        // the first official api calls `municipio` what the bulk files and the live official api call
        // `gobierno_local`: a record has both names
        if let Some(local) = fields.get("gobierno_local").cloned() {
            fields.insert("municipio".to_owned(), local);
        }

        if self == Self::Calles {
            let nomenclatura = format!(
                "{}, {}, {}, {}",
                text(&doc, "/nombre"),
                town(&doc),
                text(&doc, "/departamento/nombre"),
                text(&doc, "/provincia/nombre"),
            );
            doc["nomenclatura"] = nomenclatura.into();
        }

        doc
    }
}

impl IdShape {
    pub const fn numeric(lengths: &'static [usize]) -> Self {
        Self { lengths, numeric: true }
    }
}

impl Parent {
    fn contains(&self, reference: &Reference, exact: bool) -> Condition {
        let name = match reference {
            Reference::Ids(ids) => return col(self.column).is_in(ids),
            Reference::Name(name) => name,
        };

        let parents = db::table("places")
            .filter(col("kind").eq(self.kind))
            .filter(col("retired_at").is_null());
        let parents = if exact {
            parents.filter(equal(name))
        } else {
            parents.filter(containing(name) | words(name) | similar(name))
        };

        // only the best matches count: "buenos aires" must not select the city of that name too
        let best = parents.clone().select([db::expr(rank(name)).min()]);

        col(self.column).is_in(parents.filter(db::expr(rank(name)).eq(best)).select(["id"]))
    }
}

/// the text at a JSON pointer, or an empty text.
pub fn text<'a>(doc: &'a Value, pointer: &str) -> &'a str {
    doc.pointer(pointer).and_then(Value::as_str).unwrap_or_default()
}

/// the town of a street in a `nomenclatura`: its locality, or its census locality when georef gives none.
pub fn town(street: &Value) -> &str {
    match text(street, "/localidad/nombre") {
        "" => text(street, "/localidad_censal/nombre"),
        locality => locality,
    }
}

fn ordered(rows: Builder, search: &Search) -> Builder {
    let rows = match (search.order, search.name.as_deref()) {
        (Some(Order::Name), _) => rows.order_by("name_norm"),
        (None, Some(name)) if !search.exact => rows
            .order_by(rank(name))
            // inside a rank, the names that are nearest to the whole text come first
            .order_by(db::raw!("similarity(lower(unaccent({name}::text)), name_norm)").desc())
            .order_by("name_norm"),
        _ => rows,
    };

    rows.order_by("id")
}

fn equal(name: &str) -> Raw {
    db::raw!("name_norm = lower(unaccent({name}::text))")
}

fn containing(name: &str) -> Raw {
    let part = format!("%{}%", escape_like(name));

    db::raw!("name_norm LIKE lower(unaccent({part}::text))")
}

/// the name has every word of the text in any order. a synonym counts as its word ("avenida" finds "AV"), stop
/// words do not count, and the last word can be the start of a word. the subquery runs the function one time.
fn words(name: &str) -> Raw {
    db::raw!("words @@ (SELECT search_query(lower(unaccent({name}::text))))")
}

/// as `words`, and a word of the text can have wrong letters.
fn near_words(name: &str) -> Raw {
    db::raw!("words @@ (SELECT search_query_fuzzy(lower(unaccent({name}::text))))")
}

/// the text is similar to whole words of the row's name (pg_trgm, threshold 0.5): one wrong letter in a word of
/// five letters or more still matches.
fn similar(name: &str) -> Raw {
    db::raw!("lower(unaccent({name}::text)) <<% name_norm")
}

/// 0 for the same name, 1 for a name that starts with the text, 2 for a name that contains it, 3 for a similar name.
fn rank(name: &str) -> Raw {
    let start = format!("{}%", escape_like(name));
    let part = format!("%{}%", escape_like(name));

    db::raw!(
        "CASE WHEN name_norm = lower(unaccent({name}::text)) THEN 0
              WHEN name_norm LIKE lower(unaccent({start}::text)) THEN 1
              WHEN name_norm LIKE lower(unaccent({part}::text)) THEN 2
              ELSE 3 END"
    )
}

fn escape_like(text: &str) -> String {
    text.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}
