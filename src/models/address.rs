use laravel::db;
use serde_json::{Value, json};

use super::entity::{Entity, FieldSets, Search, text, town};

/// the field sets of the official `params.py`, and `localidad`, which the live official api also gives.
pub const FIELDS: FieldSets = FieldSets {
    basic: &[
        "altura.valor",
        "calle.id",
        "calle.nombre",
        "calle_cruce_1.id",
        "calle_cruce_1.nombre",
        "calle_cruce_2.id",
        "calle_cruce_2.nombre",
        "nomenclatura",
    ],
    standard: &[
        "provincia.id",
        "provincia.nombre",
        "departamento.id",
        "departamento.nombre",
        "localidad_censal.id",
        "localidad_censal.nombre",
        "localidad.id",
        "localidad.nombre",
        "altura.unidad",
        "piso",
        "calle.categoria",
        "calle_cruce_1.categoria",
        "calle_cruce_2.categoria",
        "ubicacion.lat",
        "ubicacion.lon",
    ],
    complete: &["fuente"],
};

/// the streets that one name of an address can match, as in the official api.
const MAX_STREETS: u64 = 5000;

/// the data writes the type of a street in a short form: 8,119 names start with "AV" and 162 with "AVENIDA".
const SHORT_TYPES: [(&str, &str); 5] = [
    ("avenida", "av"),
    ("avda", "av"),
    ("pasaje", "pje"),
    ("boulevard", "bv"),
    ("bulevar", "bv"),
];

const STREET_TYPES: [&str; 14] = [
    "calle",
    "av",
    "avda",
    "avenida",
    "bv",
    "boulevard",
    "bulevar",
    "diag",
    "diagonal",
    "pje",
    "pasaje",
    "ruta",
    "rn",
    "rp",
];

const NUMBER_LABELS: [&str; 10] = [
    "n°",
    "nº",
    "n",
    "nro",
    "numero",
    "número",
    "#",
    "km",
    "kilometro",
    "kilómetro",
];

const FLOOR_WORDS: [&str; 10] = [
    "piso",
    "pb",
    "p.b",
    "dto",
    "dpto",
    "depto",
    "departamento",
    "oficina",
    "of",
    "planta",
];

const NO_NUMBER: [&str; 4] = ["s/n", "sn", "s/n°", "s/nº"];

/// the parts of an address such as "Av. corrientes 1234 2° B" or "Corrientes y Uruguay".
#[derive(Debug, PartialEq)]
pub struct Address {
    /// one name, or two names for the corner of two streets.
    pub streets: Vec<String>,
    pub number: Option<f64>,
    pub unit: Option<String>,
    pub floor: Option<String>,
}

impl Address {
    /// reads the parts of an address. returns `None` when the text has no street name.
    ///
    /// this is a small subset of the official parser (georef-ar-address), which uses a grammar. an address
    /// between two streets ("A entre B y C") is read as an address on A only.
    pub fn parse(address: &str) -> Option<Self> {
        let cleaned = address
            .replace(['"', '|'], " ")
            .replace(", ", " ")
            .replace(" ,", " ")
            .split_whitespace()
            .map(without_parentheses)
            .collect::<Vec<_>>()
            .join(" ");
        let words: Vec<&str> = cleaned.trim_end_matches(',').split_whitespace().collect();

        let end = words
            .iter()
            .position(|word| matches!(lower(word).as_str(), "entre" | "e/" | "e/calles"))
            .unwrap_or(words.len());
        let words = &words[..end];

        let (main, crossing) = match (1..words.len().saturating_sub(1)).find(|&at| joins_streets(words, at)) {
            Some(at) => (&words[..at], Some(&words[at + 1..])),
            None => (words, None),
        };

        let (name, number, unit, floor) = split_number(main);

        let mut streets = vec![street_name(name)?];
        if let Some(crossing) = crossing {
            streets.push(street_name(crossing)?);
        }

        Some(Self {
            streets,
            number,
            unit,
            floor,
        })
    }

    /// the address as the official api shows it under `parametros`.
    pub fn to_json(&self) -> Value {
        json!({
            "altura": { "valor": self.number.map(|number| number.to_string()), "unidad": self.unit },
            "calles": self.streets,
            "piso": self.floor,
            "tipo": if self.streets.len() == 2 { "intersection" } else { "simple" },
        })
    }

    /// one page of the places of the address on the streets that `streets` allows, and the count of all the
    /// places.
    pub async fn locate(&self, streets: &Search, limit: u64, offset: u64) -> laravel::Result<(Vec<Value>, u64)> {
        let main = street_ids(&self.streets[0], streets).await?;
        let (limit, offset) = (limit.cast_signed(), offset.cast_signed());

        let Some(crossing) = self.streets.get(1) else {
            return self.on_blocks(&main, streets.exact, limit, offset).await;
        };

        let crossing = street_ids(crossing, streets).await?;

        self.on_corners(&main, &crossing, limit, offset).await
    }

    /// one place for each street, as the live official api gives. the number goes on the block whose range of
    /// numbers holds it, at its share of the range, as the official `geometry.py` does. georef has blocks with a
    /// range that is too wide (0 to 3999), so of the blocks that hold the number the one on the side of its
    /// parity wins, then the one with the shortest range. a street without a block for the number has no place
    /// (`ubicacion` is null), and with `exacto` it is left out. the streets keep the order of the name search,
    /// and of the streets with one name, those with a place come first. the center of a block is the place when the
    /// block has no usable range or line, and when the address has no number.
    // ponytail: the total is 0 when `inicio` is past the last place, add a count query if a client needs it
    async fn on_blocks(
        &self,
        streets: &[String],
        exact: bool,
        limit: i64,
        offset: i64,
    ) -> laravel::Result<(Vec<Value>, u64)> {
        let number = self.number;

        let rows = db::query!(
            "WITH wanted AS (SELECT {number}::float8 AS number, mod({number}::numeric, 2) AS parity)
             SELECT chosen.doc, ST_Y(place.point), ST_X(place.point), chosen.total
             FROM (
                 SELECT street.doc, wanted.number, best.*, count(*) OVER () AS total,
                        min(found.rank) OVER (PARTITION BY street.name_norm) AS name_rank, found.rank
                 FROM wanted
                 CROSS JOIN jsonb_array_elements_text({streets}::jsonb) WITH ORDINALITY AS found(id, rank)
                 JOIN located_streets street ON street.id = found.id
                 CROSS JOIN LATERAL (
                     SELECT block.geom, side.range_start, side.range_end, COALESCE(held.on_right OR held.on_left, false) AS holds
                     FROM blocks block
                     CROSS JOIN LATERAL (
                         SELECT wanted.number BETWEEN block.start_right AND block.end_right AS on_right,
                                wanted.number BETWEEN block.start_left AND block.end_left AS on_left
                     ) held
                     CROSS JOIN LATERAL (
                         SELECT held.on_right AND mod(block.start_right, 2) = wanted.parity
                                    AND mod(block.end_right, 2) = wanted.parity AS on_right,
                                held.on_left AND mod(block.start_left, 2) = wanted.parity
                                    AND mod(block.end_left, 2) = wanted.parity AS on_left
                     ) even
                     CROSS JOIN LATERAL (
                         SELECT COALESCE(even.on_right OR (held.on_right AND NOT even.on_left), false) AS is_right
                     ) picked
                     CROSS JOIN LATERAL (
                         SELECT CASE WHEN picked.is_right THEN block.start_right ELSE block.start_left END AS range_start,
                                CASE WHEN picked.is_right THEN block.end_right ELSE block.end_left END AS range_end
                     ) side
                     WHERE block.street_id = street.id
                     ORDER BY (held.on_right OR held.on_left) DESC NULLS LAST,
                              (even.on_right OR even.on_left) DESC NULLS LAST,
                              side.range_end - side.range_start,
                              block.id
                     LIMIT 1
                 ) best
                 WHERE NOT {exact} OR wanted.number IS NULL OR best.holds
                 ORDER BY name_rank, best.holds DESC, found.rank
                 LIMIT {limit} OFFSET {offset}
             ) chosen
             CROSS JOIN LATERAL (SELECT ST_LineMerge(chosen.geom) AS line) shape
             CROSS JOIN LATERAL (
                 SELECT CASE WHEN chosen.number IS NOT NULL AND NOT chosen.holds THEN NULL
                             WHEN chosen.number IS NOT NULL
                                  AND GeometryType(shape.line) = 'LINESTRING'
                                  AND chosen.range_start < chosen.range_end
                             THEN ST_LineInterpolatePoint(
                                 shape.line,
                                 (chosen.number - chosen.range_start) / (chosen.range_end - chosen.range_start)
                             )
                             ELSE ST_Centroid(chosen.geom) END AS point
             ) place
             ORDER BY chosen.name_rank, chosen.holds DESC, chosen.rank"
        )
        .select_as::<(Value, Option<f64>, Option<f64>, i64)>()
        .await?;

        let total = rows.first().map_or(0, |row| row.3.cast_unsigned());
        let places = rows
            .iter()
            .map(|(street, lat, lon, _)| self.place(street, None, *lat, *lon))
            .collect();

        Ok((places, total))
    }

    /// the place of a corner is the point of the `intersections` table. a number in the address does not move
    /// it: the official api uses the place of the number on the first street when it is near the corner.
    // ponytail: same limit of the total as in `on_blocks`
    async fn on_corners(
        &self,
        main: &[String],
        crossing: &[String],
        limit: i64,
        offset: i64,
    ) -> laravel::Result<(Vec<Value>, u64)> {
        let rows = db::query!(
            "WITH main AS (
                 SELECT * FROM jsonb_array_elements_text({main}::jsonb) WITH ORDINALITY AS found(id, rank)
             ),
             crossing AS (
                 SELECT jsonb_array_elements_text({crossing}::jsonb) AS id
             ),
             corners AS (
                 SELECT corner.id, corner.geom, main.rank, main.id AS main_id, crossing.id AS crossing_id
                 FROM intersections corner
                 JOIN main ON main.id = corner.street_a_id
                 JOIN crossing ON crossing.id = corner.street_b_id
                 UNION ALL
                 SELECT corner.id, corner.geom, main.rank, main.id, crossing.id
                 FROM intersections corner
                 JOIN main ON main.id = corner.street_b_id
                 JOIN crossing ON crossing.id = corner.street_a_id
             )
             SELECT street.doc, other.doc, ST_Y(corners.geom), ST_X(corners.geom), count(*) OVER ()
             FROM corners
             JOIN located_streets street ON street.id = corners.main_id
             JOIN located_streets other ON other.id = corners.crossing_id
             ORDER BY corners.rank, corners.id
             LIMIT {limit} OFFSET {offset}"
        )
        .select_as::<(Value, Value, Option<f64>, Option<f64>, i64)>()
        .await?;

        let total = rows.first().map_or(0, |row| row.4.cast_unsigned());
        let places = rows
            .iter()
            .map(|(street, other, lat, lon, _)| self.place(street, Some(other), *lat, *lon))
            .collect();

        Ok((places, total))
    }

    /// an item of the response, in the `direccion` shape of the official api.
    fn place(&self, street: &Value, crossing: Option<&Value>, lat: Option<f64>, lon: Option<f64>) -> Value {
        let number = self.number.filter(|number| *number != 0.0);
        let mut nomenclatura = text(street, "/nombre").to_owned();
        if let Some(number) = number {
            nomenclatura.push_str(&format!(" {number}"));
        }
        if let Some(crossing) = crossing {
            nomenclatura.push_str(&format!(" (ESQUINA {})", text(crossing, "/nombre")));
        }

        json!({
            "altura": { "valor": self.number.map(whole_or_decimal), "unidad": self.unit },
            "calle": street_reference(Some(street)),
            "calle_cruce_1": street_reference(crossing),
            "calle_cruce_2": street_reference(None),
            "piso": self.floor,
            "nomenclatura": format!(
                "{nomenclatura}, {}, {}, {}",
                town(street),
                text(street, "/departamento/nombre"),
                text(street, "/provincia/nombre"),
            ),
            "ubicacion": { "lat": lat, "lon": lon },
            "provincia": street["provincia"],
            "departamento": street["departamento"],
            "localidad_censal": street["localidad_censal"],
            "localidad": street["localidad"],
            "fuente": street["fuente"],
        })
    }
}

async fn street_ids(name: &str, streets: &Search) -> laravel::Result<Vec<String>> {
    let named = Search {
        name: Some(name.to_owned()),
        ..streets.clone()
    };

    Entity::Calles.ids(&named, MAX_STREETS).await
}

fn street_reference(street: Option<&Value>) -> Value {
    let field = |name: &str| street.map_or(Value::Null, |street| street[name].clone());

    json!({ "id": field("id"), "nombre": field("nombre"), "categoria": field("categoria") })
}

/// 1234.0 is the number 1234 in JSON, as in the official api.
fn whole_or_decimal(number: f64) -> Value {
    if number.fract() == 0.0 && number.abs() < 1e15 {
        return json!(number as i64);
    }

    json!(number)
}

/// splits the words of one street in its name, its door number with the label before it, and the floor.
fn split_number<'a>(words: &'a [&'a str]) -> (&'a [&'a str], Option<f64>, Option<String>, Option<String>) {
    let floor_at = (1..words.len())
        .find(|&at| FLOOR_WORDS.contains(&bare(words[at]).as_str()))
        .unwrap_or(words.len());
    let (words, floor) = words.split_at(floor_at);

    for at in 1..words.len() {
        let Some((glued_label, number)) = door_number(words[at]) else {
            continue;
        };

        let before = bare(words[at - 1]);
        let labeled = at >= 2 && (NUMBER_LABELS.contains(&before.as_str()) || before == "al");
        let in_name = STREET_TYPES.contains(&before.as_str())
            || (at == 1 && before == "c")
            || words.get(at + 1).is_some_and(|word| lower(word) == "de");

        // "calle 13", "ruta 3", "9 de julio" and "c 63 - arenales" are names
        if glued_label.is_none() && !labeled && in_name {
            continue;
        }

        let name = if labeled { &words[..at - 1] } else { &words[..at] };
        let unit = match glued_label {
            Some(label) => Some(label.to_owned()),
            None => (labeled && before != "al").then(|| words[at - 1].to_owned()),
        };

        return (name, Some(number), unit, join(&[&words[at + 1..], floor].concat()));
    }

    let name = match words.split_last() {
        Some((last, name)) if !name.is_empty() && NO_NUMBER.contains(&lower(last).as_str()) => name,
        _ => words,
    };

    (name, None, None, join(floor))
}

/// the word without its parentheses. "(13)" keeps them: it is a part of names such as "D ZERPA (13)", and a
/// number in parentheses is never a door number.
fn without_parentheses(word: &str) -> String {
    let code = word.strip_prefix('(').and_then(|rest| rest.strip_suffix(')'));

    if code.is_some_and(|code| !code.is_empty() && code.bytes().all(|byte| byte.is_ascii_digit())) {
        return word.to_owned();
    }

    word.replace(['(', ')'], " ")
}

/// the number of a word such as "1234", "12,5" or "N°1234", with its label when the word has one.
fn door_number(word: &str) -> Option<(Option<&str>, f64)> {
    let word = word.trim_end_matches(['.', ';']);
    let digits_at = word.find(|c: char| c.is_ascii_digit())?;
    let (label, digits) = word.split_at(digits_at);

    if !label.is_empty() && !matches!(lower(label).as_str(), "n°" | "nº" | "#") {
        return None;
    }

    let is_number = digits
        .split([',', '.'])
        .all(|part| !part.is_empty() && part.len() <= 9 && part.bytes().all(|byte| byte.is_ascii_digit()));
    if !is_number || digits.split([',', '.']).count() > 2 {
        return None;
    }

    let number = digits.replace(',', ".").parse().ok()?;

    Some(((!label.is_empty()).then_some(label), number))
}

/// "y", "e" before an "i" sound, and "esquina" join the two streets of a corner.
fn joins_streets(words: &[&str], at: usize) -> bool {
    match lower(words[at]).as_str() {
        "y" | "esquina" | "esq" | "esq." => true,
        "e" => {
            let next = lower(words[at + 1]);
            next.starts_with(['i', 'y']) || next.starts_with("hi")
        }
        _ => false,
    }
}

/// the name to search: without the dots of abbreviations, and with the type of the street as the data writes it.
// ponytail: only the first word gets the short form, add the words inside a name (general, doctor) if searches miss
fn street_name(words: &[&str]) -> Option<String> {
    let mut words: Vec<&str> = words.iter().map(|word| word.trim_end_matches('.')).collect();

    if let [first, _, ..] = words.as_mut_slice()
        && let Some((_, short)) = SHORT_TYPES.iter().find(|(long, _)| *long == lower(first))
    {
        *first = short;
    }

    join(&words)
}

fn join(words: &[&str]) -> Option<String> {
    (!words.is_empty()).then(|| words.join(" "))
}

fn lower(word: &str) -> String {
    word.to_lowercase()
}

/// the word in lowercase and without the dot of an abbreviation.
fn bare(word: &str) -> String {
    lower(word).trim_end_matches('.').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(address: &str) -> (Vec<String>, Option<f64>, Option<String>, Option<String>) {
        let address = Address::parse(address).expect("the address has a street");

        (address.streets, address.number, address.unit, address.floor)
    }

    fn street(name: &str) -> Vec<String> {
        vec![name.to_owned()]
    }

    #[test]
    fn it_reads_the_parts_of_an_address() {
        assert_eq!(
            parts("Corrientes 1234"),
            (street("Corrientes"), Some(1234.0), None, None)
        );
        assert_eq!(
            parts("Av. Corrientes 1234, 2° B"),
            (street("Av Corrientes"), Some(1234.0), None, Some("2° B".to_owned()))
        );
        assert_eq!(
            parts("Avenida 9 de Julio N° 1000 piso 3"),
            (
                street("av 9 de Julio"),
                Some(1000.0),
                Some("N°".to_owned()),
                Some("piso 3".to_owned())
            )
        );
        assert_eq!(parts("Calle 13 1234"), (street("Calle 13"), Some(1234.0), None, None));
        assert_eq!(parts("25 de Mayo 300"), (street("25 de Mayo"), Some(300.0), None, None));
        assert_eq!(
            parts("Sarmiento al 500"),
            (street("Sarmiento"), Some(500.0), None, None)
        );
        assert_eq!(
            parts("Mitre #1234"),
            (street("Mitre"), Some(1234.0), Some("#".to_owned()), None)
        );
        assert_eq!(
            parts("Ruta 3 km 45,5"),
            (street("Ruta 3"), Some(45.5), Some("km".to_owned()), None)
        );
        assert_eq!(parts("San Martín s/n"), (street("San Martín"), None, None, None));
        assert_eq!(parts("Leandro N Alem"), (street("Leandro N Alem"), None, None, None));
        // the names of the data that have a number of their own
        assert_eq!(
            parts("C 63 - ARENALES 1175"),
            (street("C 63 - ARENALES"), Some(1175.0), None, None)
        );
        assert_eq!(
            parts("D ZERPA (13) 175"),
            (street("D ZERPA (13)"), Some(175.0), None, None)
        );
        assert_eq!(
            parts("Juan C 500 (fondo)"),
            (street("Juan C"), Some(500.0), None, Some("fondo".to_owned()))
        );
    }

    #[test]
    fn it_reads_a_corner_and_drops_a_between_part() {
        assert_eq!(
            parts("Corrientes y Uruguay").0,
            vec!["Corrientes".to_owned(), "Uruguay".to_owned()]
        );
        assert_eq!(
            parts("Tucumán 1300 esq. Belgrano"),
            (
                vec!["Tucumán".to_owned(), "Belgrano".to_owned()],
                Some(1300.0),
                None,
                None
            )
        );
        assert_eq!(
            parts("Santa Fe 1500 entre Paraná y Uruguay"),
            (street("Santa Fe"), Some(1500.0), None, None)
        );
        assert_eq!(Address::parse("  ,  "), None);
    }
}
