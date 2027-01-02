use aidoku::{
	HashMap,
	alloc::{String, Vec},
};
use serde_json::Value;

// The objects of a page's data that have a list under one of the keys
pub fn sections(flight: &str, keys: &[&str]) -> Vec<Value> {
	let mut found = Vec::new();
	let mut texts = HashMap::new();
	let mut rest = flight;
	while let Some((id, row)) = rest.split_once(':') {
		// Text rows (`id:T<hex byte length>,<bytes>`) can hold newlines and touch the next row
		if let Some((length, text)) = row.strip_prefix('T').and_then(|raw| raw.split_once(','))
			&& let Ok(length) = usize::from_str_radix(length, 16)
			&& let Some(body) = text.get(..length)
		{
			texts.insert(id, body);
			rest = text[length..].trim_start_matches('\n');
		} else {
			let (line, next) = row.split_once('\n').unwrap_or((row, ""));
			if let Ok(value) = serde_json::from_str(line) {
				collect(value, keys, &mut found);
			}
			rest = next;
		}
	}
	for value in &mut found {
		resolve(value, &texts);
	}
	found
}

fn collect(value: Value, keys: &[&str], found: &mut Vec<Value>) {
	match value {
		Value::Object(object)
			if keys
				.iter()
				.any(|key| object.get(*key).is_some_and(Value::is_array)) =>
		{
			found.push(Value::Object(object));
		}
		Value::Object(object) => object
			.into_iter()
			.for_each(|(_, value)| collect(value, keys, found)),
		Value::Array(values) => values
			.into_iter()
			.for_each(|value| collect(value, keys, found)),
		_ => {}
	}
}

fn resolve(value: &mut Value, texts: &HashMap<&str, &str>) {
	match value {
		Value::String(string) => {
			if string.starts_with("$$") {
				string.remove(0);
			} else if let Some(text) = string.strip_prefix('$').and_then(|id| texts.get(id)) {
				*string = String::from(*text);
			}
		}
		Value::Object(object) => object.values_mut().for_each(|value| resolve(value, texts)),
		Value::Array(values) => values.iter_mut().for_each(|value| resolve(value, texts)),
		_ => {}
	}
}
