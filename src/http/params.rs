use std::collections::BTreeMap;

use laravel::errors::Status;
use laravel::prelude::*;
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::models::entity::{FieldSets, IdShape, Order, Parent, Reference};

use super::shape::Shape;

/// the limits of the official api.
const MAX_RESULTS: u64 = 5000;
const MAX_WINDOW: u64 = 10_000;

/// the official api has no limit for a text. a name search with a long text is slow, and no name is this long.
const MAX_TEXT: usize = 200;
const TOO_LONG: &str = "El campo debe tener 200 caracteres o menos.";

const UNKNOWN: u16 = 1000;
const INVALID_VALUE: u16 = 1001;
const INVALID_CHOICE: u16 = 1002;
const REQUIRED: u16 = 1003;
const REPEATED: u16 = 1006;
const INVALID_SET: u16 = 1009;

/// the parameter errors of a request, as the items of the `errores` list of the official api.
#[derive(Debug, thiserror::Error, Status)]
#[error("the request has invalid parameters")]
#[status(400)]
pub struct InvalidParams(pub Vec<Value>);

/// reads the query string as the official api does: each parameter has a type, and an unknown parameter, a
/// repeated one or a bad value is an error. the messages are the ones of the official `strings.py`.
pub struct QueryParams {
    sent: BTreeMap<String, Vec<String>>,
    known: Vec<&'static str>,
    received: Map<String, Value>,
    errors: Vec<Value>,
}

impl QueryParams {
    pub fn of(request: &Request) -> Self {
        let mut sent: BTreeMap<String, Vec<String>> = BTreeMap::new();

        let query = request.uri().query().unwrap_or_default();
        for (name, value) in form_urlencoded::parse(query.as_bytes()) {
            sent.entry(name.into_owned()).or_default().push(value.trim().to_owned());
        }

        Self {
            sent,
            known: Vec::new(),
            received: Map::new(),
            errors: Vec::new(),
        }
    }

    /// a text that is not empty.
    pub fn text(&mut self, name: &'static str) -> Option<String> {
        let value = self.take(name)?;

        if value.is_empty() {
            return self.fail(name, INVALID_VALUE, "El campo no tiene contenido.", None);
        }
        if value.chars().count() > MAX_TEXT {
            return self.fail(name, INVALID_VALUE, TOO_LONG, None);
        }

        self.accept(name, value)
    }

    /// a flag is on when the request has it. the official api reads any value as true: here `false` and `0`
    /// are false.
    pub fn flag(&mut self, name: &'static str) -> bool {
        let Some(value) = self.take(name) else {
            return false;
        };

        let on = !matches!(value.as_str(), "false" | "0");
        self.show(name, json!(on));

        on
    }

    /// a real number from `-limit` to `limit`.
    pub fn number(&mut self, name: &'static str, limit: f64) -> Option<f64> {
        let value = self.take(name)?;

        match value.parse::<f64>() {
            Ok(number) if number < -limit => {
                let message = format!("El número debe ser igual o mayor que -{limit}.");
                self.fail(name, INVALID_VALUE, &message, None)
            }
            Ok(number) if number > limit => {
                let message = format!("El número debe ser menor o igual que {limit}.");
                self.fail(name, INVALID_VALUE, &message, None)
            }
            Ok(number) if number.is_finite() => self.accept(name, number),
            _ => self.fail(name, INVALID_VALUE, "El parámetro no es un número real.", None),
        }
    }

    /// fails when the request does not have the parameter. `read` reports the other errors.
    pub fn required<T>(&mut self, name: &'static str, read: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        if self.sent.contains_key(name) {
            return read(self);
        }

        self.known.push(name);
        let message = format!("El parámetro '{name}' es obligatorio.");

        self.fail(name, REQUIRED, &message, None)
    }

    pub fn order(&mut self) -> Option<Order> {
        match self.choice("orden", &["id", "nombre"])? {
            "id" => Some(Order::Id),
            _ => Some(Order::Name),
        }
    }

    /// a list of ids with commas between them. a short id gets zeros on its left.
    pub fn ids(&mut self, name: &'static str, shape: IdShape) -> Option<Vec<String>> {
        let value = self.take(name)?;

        match parse_ids(&value, shape) {
            Ok(ids) => self.accept(name, ids),
            Err(message) => self.fail(name, INVALID_VALUE, &message, None),
        }
    }

    /// a parent filter: a value that has the shape of ids is a list of ids, any other value is a name.
    pub fn parent(&mut self, parent: &'static Parent) -> Option<(&'static Parent, Reference)> {
        let value = self.take(parent.param)?;

        if let Ok(ids) = parse_ids(&value, parent.id) {
            return self.accept(parent.param, ids).map(|ids| (parent, Reference::Ids(ids)));
        }

        if value.is_empty() {
            let message = "El valor del parámetro no es válido.";
            return self.fail(parent.param, INVALID_VALUE, message, None);
        }
        if value.chars().count() > MAX_TEXT {
            return self.fail(parent.param, INVALID_VALUE, TOO_LONG, None);
        }

        self.accept(parent.param, value)
            .map(|name| (parent, Reference::Name(name)))
    }

    /// `max` and `inicio`, as a limit and an offset.
    pub fn page(&mut self, default_max: u64) -> (u64, u64) {
        let max = self.integer("max", 1, MAX_RESULTS);
        let offset = self.integer("inicio", 0, MAX_WINDOW);

        let (max, offset) = (max.unwrap_or(default_max), offset.unwrap_or(0));

        if max + offset > MAX_WINDOW {
            let message = format!("La suma de parámetros 'max', 'inicio' debe ser menor o igual que {MAX_WINDOW}.");
            self.fail::<()>("max", INVALID_SET, &message, None);
            self.fail::<()>("inicio", INVALID_SET, &message, None);
        }

        (max, offset)
    }

    /// `campos`, `aplanar` and `formato`: the parameters that give the items of a response their shape.
    pub fn shape(&mut self, sets: FieldSets) -> Shape {
        // the other formats of the official api (csv, xml, shp, geojson) are not served
        self.choice("formato", &["json"]);

        Shape {
            fields: self.fields(sets),
            flat: self.flag("aplanar"),
        }
    }

    /// puts the parsed form of a parameter under `parametros`, in place of the text that the request sent.
    pub fn show(&mut self, name: &'static str, value: Value) {
        self.received.insert(name.to_owned(), value);
    }

    /// the parameters that the request sent, for the `parametros` key of the response.
    pub fn finish(mut self) -> Result<Map<String, Value>, InvalidParams> {
        let unknown: Vec<String> = self
            .sent
            .keys()
            .filter(|name| !self.known.contains(&name.as_str()))
            .cloned()
            .collect();

        for name in unknown {
            let message = "El parámetro especificado no existe. Los parámetros aceptados están listados bajo la \
                           clave 'ayuda'.";
            let help = json!(self.known);
            self.fail::<()>(&name, UNKNOWN, message, Some(help));
        }

        if self.errors.is_empty() {
            Ok(self.received)
        } else {
            Err(InvalidParams(self.errors))
        }
    }

    fn choice(&mut self, name: &'static str, choices: &[&'static str]) -> Option<&'static str> {
        let value = self.take(name)?;

        match choices.iter().find(|choice| **choice == value) {
            Some(choice) => self.accept(name, *choice),
            None => {
                let message = "El parámetro debe tomar el valor de uno de los listados bajo la clave 'ayuda'.";
                self.fail(name, INVALID_CHOICE, message, Some(json!(choices)))
            }
        }
    }

    fn integer(&mut self, name: &'static str, min: u64, max: u64) -> Option<u64> {
        let value = self.take(name)?;

        match value.parse::<i64>() {
            Err(_) => self.fail(name, INVALID_VALUE, "El parámetro no es un número entero.", None),
            Ok(number) if number < min.cast_signed() => {
                let message = format!("El número debe ser igual o mayor que {min}.");
                self.fail(name, INVALID_VALUE, &message, None)
            }
            Ok(number) if number > max.cast_signed() => {
                let message = format!("El número debe ser menor o igual que {max}.");
                self.fail(name, INVALID_VALUE, &message, None)
            }
            Ok(number) => self.accept(name, number.cast_unsigned()),
        }
    }

    /// the fields that `campos` selects, in the order of the alphabet. without `campos`, the standard set.
    fn fields(&mut self, sets: FieldSets) -> Vec<&'static str> {
        let mut standard = [sets.basic, sets.standard].concat();
        let mut complete = [sets.basic, sets.standard, sets.complete].concat();
        standard.sort_unstable();
        complete.sort_unstable();

        let Some(value) = self.take("campos") else {
            return standard;
        };

        let listed = match value.as_str() {
            "basico" => Ok(sets.basic.to_vec()),
            "estandar" => Ok(standard.clone()),
            "completo" => Ok(complete.clone()),
            _ => list_fields(&value, sets.basic, &complete),
        };

        match listed {
            Ok(mut fields) => {
                fields.sort_unstable();
                fields.dedup();
                self.show("campos", json!(fields));

                fields
            }
            Err((code, message)) => {
                let help = (code == INVALID_CHOICE).then(|| json!(complete));
                self.fail::<()>("campos", code, message, help);

                standard
            }
        }
    }

    /// the value of a parameter that the request sent one time.
    fn take(&mut self, name: &'static str) -> Option<String> {
        self.known.push(name);

        match self.sent.get(name)?.as_slice() {
            [value] => Some(value.clone()),
            _ => self.fail(name, REPEATED, "El parámetro está repetido.", None),
        }
    }

    fn accept<T: Serialize>(&mut self, name: &'static str, value: T) -> Option<T> {
        self.received.insert(name.to_owned(), json!(value));

        Some(value)
    }

    fn fail<T>(&mut self, name: &str, code: u16, message: &str, help: Option<Value>) -> Option<T> {
        let mut error = json!({
            "nombre_parametro": name,
            "codigo_interno": code,
            "mensaje": message,
            "ubicacion": "querystring",
        });
        if let Some(help) = help {
            error["ayuda"] = help;
        }

        self.errors.push(error);

        None
    }
}

/// the fields of a list with commas. the name of a group such as `provincia` selects all the fields of the
/// group, and the basic fields are always in.
fn list_fields(
    value: &str,
    basic: &[&'static str],
    complete: &[&'static str],
) -> Result<Vec<&'static str>, (u16, &'static str)> {
    if value.is_empty() {
        return Err((INVALID_VALUE, "La lista no contiene valores."));
    }

    let parts: Vec<&str> = value.split(',').map(str::trim).collect();
    let mut fields = basic.to_vec();

    for (at, part) in parts.iter().enumerate() {
        if parts[..at].contains(part) {
            return Err((INVALID_VALUE, "La lista contiene valores repetidos."));
        }

        let group = format!("{part}.");
        let selected: Vec<&'static str> = complete
            .iter()
            .filter(|field| *field == part || field.starts_with(&group))
            .copied()
            .collect();

        if selected.is_empty() {
            return Err((
                INVALID_CHOICE,
                "El parámetro debe consistir en una lista de ítems separados por comas. Los valores posibles de \
                 los ítems se listan bajo la clave 'ayuda'. Alternativamente, se pueden especificar los valores \
                 'basico', 'estandar' o 'completo'.",
            ));
        }

        fields.extend(selected);
    }

    Ok(fields)
}

fn parse_ids(value: &str, shape: IdShape) -> Result<Vec<String>, String> {
    let longest = shape.lengths[shape.lengths.len() - 1];
    // one length: the id can lack one zero. several lengths: the id goes to the first length that holds it
    let shortest = if shape.lengths.len() == 1 { longest - 1 } else { 1 };

    let mut ids: Vec<String> = Vec::new();

    for id in value.split(',').map(str::trim) {
        let well_formed = if shape.numeric {
            id.bytes().all(|byte| byte.is_ascii_digit())
        } else {
            id.bytes().all(|byte| byte.is_ascii_alphanumeric())
        };

        if !well_formed || id.len() < shortest || id.len() > longest {
            let lengths: Vec<String> = shape.lengths.iter().map(ToString::to_string).collect();
            let numeric = if shape.numeric { " numérico y" } else { "" };

            return Err(format!(
                "Cada ID debe ser{numeric} de longitud {}.",
                lengths.join(" ó ")
            ));
        }

        let width = *shape
            .lengths
            .iter()
            .find(|width| **width >= id.len())
            .unwrap_or(&longest);
        let id = format!("{id:0>width$}");

        if ids.contains(&id) {
            return Err(format!("La lista no debe contener ID repetidos (ID repetido: {id})."));
        }

        ids.push(id);
    }

    if ids.len() as u64 > MAX_RESULTS {
        return Err(format!("La cantidad de ID debe ser menor o igual que {MAX_RESULTS}."));
    }

    Ok(ids)
}
