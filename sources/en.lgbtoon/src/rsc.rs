use crate::api::{BASE_URL, ok};
use aidoku::{
	HashMap, Result,
	alloc::{String, Vec, format},
	imports::net::Request,
};
use serde::de::DeserializeOwned;
use serde_json::Value;

pub fn fetch(path: &str) -> Result<String> {
	let separator = if path.contains('?') { '&' } else { '?' };
	ok(Request::get(format!("{BASE_URL}{path}{separator}_rsc"))?
		.header("RSC", "1")
		.header("Referer", &format!("{BASE_URL}/"))
		.send()?)?
	.get_string()
}

pub fn extract<T: DeserializeOwned>(flight: &str, keys: &[&str]) -> Option<T> {
	let mut json_rows = Vec::new();
	let mut texts = HashMap::new();
	let mut rest = flight;
	// Text rows (`id:T<hex byte length>,<bytes>`) carry no trailing newline delimiter.
	while let Some((id, row)) = rest.split_once(':') {
		if let Some((length, text)) = row.strip_prefix('T').and_then(|raw| raw.split_once(','))
			&& let Ok(length) = usize::from_str_radix(length, 16)
			&& let Some(body) = text.get(..length)
		{
			texts.insert(id, body);
			rest = text[length..].trim_start_matches('\n');
		} else {
			let (line, next) = row.split_once('\n').unwrap_or((row, ""));
			json_rows.push(line);
			rest = next;
		}
	}
	let mut value = json_rows
		.into_iter()
		.find_map(|line| find(serde_json::from_str(line).ok()?, keys))?;
	resolve(&mut value, &texts);
	serde_json::from_value(value).ok()
}

fn find(value: Value, keys: &[&str]) -> Option<Value> {
	match value {
		Value::Object(object) if keys.iter().all(|key| object.contains_key(*key)) => {
			Some(Value::Object(object))
		}
		Value::Object(object) => object.into_iter().find_map(|(_, value)| find(value, keys)),
		Value::Array(values) => values.into_iter().find_map(|value| find(value, keys)),
		_ => None,
	}
}

fn resolve(value: &mut Value, texts: &HashMap<&str, &str>) {
	match value {
		Value::String(string) => {
			if string.starts_with("$$") {
				string.remove(0);
			} else if let Some(id) = string
				.strip_prefix('$')
				.filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_hexdigit()))
				&& let Some(text) = texts.get(id)
			{
				*string = (*text).into();
			}
		}
		Value::Object(object) => object.values_mut().for_each(|value| resolve(value, texts)),
		Value::Array(values) => values.iter_mut().for_each(|value| resolve(value, texts)),
		_ => {}
	}
}
