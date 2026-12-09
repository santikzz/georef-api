use serde_json::{Map, Value, json};

/// how the items of a response look: the fields that `campos` selected, nested or flat (`aplanar`).
pub struct Shape {
    pub fields: Vec<&'static str>,
    pub flat: bool,
}

impl Shape {
    /// a list response of the official api.
    pub fn list(&self, key: &str, items: &[Value], total: u64, offset: u64, params: Map<String, Value>) -> Value {
        let items: Vec<Value> = items.iter().map(|item| self.item(item)).collect();

        json!({
            key: items,
            "cantidad": items.len(),
            "total": total,
            "inicio": offset,
            "parametros": params,
        })
    }

    /// a response with one item.
    pub fn one(&self, key: &str, item: &Value, params: Map<String, Value>) -> Value {
        json!({ key: self.item(item), "parametros": params })
    }

    fn item(&self, item: &Value) -> Value {
        let mut selected = Map::new();
        for field in &self.fields {
            select(item, field, &mut selected);
        }

        if !self.flat {
            return Value::Object(selected);
        }

        let mut flat = Map::new();
        for (name, value) in selected {
            flatten(name, value, &mut flat);
        }

        Value::Object(flat)
    }
}

/// copies the field at a path such as `provincia.id` from the item, when the item has it.
fn select(item: &Value, field: &str, selected: &mut Map<String, Value>) {
    let Some((group, rest)) = field.split_once('.') else {
        if let Some(value) = item.get(field) {
            selected.insert(field.to_owned(), value.clone());
        }
        return;
    };

    let Some(inner @ Value::Object(_)) = item.get(group) else {
        return;
    };

    if let Value::Object(selected) = selected.entry(group).or_insert_with(|| json!({})) {
        select(inner, rest, selected);
    }
}

/// `provincia: { id }` becomes `provincia_id`.
fn flatten(name: String, value: Value, flat: &mut Map<String, Value>) {
    let Value::Object(fields) = value else {
        flat.insert(name, value);
        return;
    };

    for (field, value) in fields {
        flatten(format!("{name}_{field}"), value, flat);
    }
}
