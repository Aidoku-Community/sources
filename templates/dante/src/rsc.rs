use crate::{Params, helpers::check_response};
use aidoku::{
	HashMap, Result,
	alloc::{String, Vec, format},
	imports::net::Request,
};
use serde::de::DeserializeOwned;
use serde_json::Value;

pub fn request(params: &Params, path: &str) -> Result<Request> {
	Ok(Request::get(format!("{}{path}", params.base_url))?.header("RSC", "1"))
}

pub fn fetch(params: &Params, path: &str) -> Result<String> {
	check_response(request(params, path)?.send()?)?.get_string()
}

pub fn objects<T: DeserializeOwned>(flight: &str, keys: &[&str]) -> Vec<T> {
	let mut found = Vec::new();
	let mut texts = HashMap::new();
	let mut rest = flight;
	while let Some((id, row)) = rest.split_once(':') {
		// Text rows (`id:T<hex byte length>,<bytes>`) can hold newlines and touch the next row.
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
	found
		.into_iter()
		.filter_map(|mut value| {
			resolve(&mut value, &texts);
			serde_json::from_value(value).ok()
		})
		.collect()
}

fn collect(value: Value, keys: &[&str], found: &mut Vec<Value>) {
	match value {
		Value::Object(object) if keys.iter().all(|key| object.contains_key(*key)) => {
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
				*string = (*text).into();
			}
		}
		Value::Object(object) => object.values_mut().for_each(|value| resolve(value, texts)),
		Value::Array(values) => values.iter_mut().for_each(|value| resolve(value, texts)),
		_ => {}
	}
}
