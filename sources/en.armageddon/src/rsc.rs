use aidoku::{
	alloc::{String, Vec, collections::BTreeMap},
	imports::html::Document,
};
use serde_json::Value;

pub fn rows(flight: &str) -> BTreeMap<String, Value> {
	let bytes = flight.as_bytes();
	let mut map = BTreeMap::new();
	let mut pos = 0;
	while pos < bytes.len() {
		if bytes[pos] == b'\n' {
			pos += 1;
			continue;
		}
		let Some(rel) = bytes[pos..].iter().position(|b| *b == b':') else {
			break;
		};
		let colon = pos + rel;
		let id = &flight[pos..colon];
		if id.is_empty() || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
			pos = match bytes[colon..].iter().position(|b| *b == b'\n') {
				Some(i) => colon + i + 1,
				None => bytes.len(),
			};
			continue;
		}
		let start = colon + 1;
		if bytes.get(start) == Some(&b'T') {
			let rest = &flight[start + 1..];
			if let Some(comma) = rest.find(',')
				&& let Ok(length) = usize::from_str_radix(&rest[..comma], 16)
			{
				let data_start = start + 1 + comma + 1;
				let end = (data_start + length).min(bytes.len());
				let text = String::from_utf8_lossy(&bytes[data_start..end]).into_owned();
				map.insert(id.into(), Value::String(text));
				pos = end;
				if bytes.get(pos) == Some(&b'\n') {
					pos += 1;
				}
				continue;
			}
		}
		let end = bytes[start..]
			.iter()
			.position(|b| *b == b'\n')
			.map(|i| start + i)
			.unwrap_or(bytes.len());
		if let Ok(value) = serde_json::from_str::<Value>(&flight[start..end]) {
			map.insert(id.into(), value);
		}
		pos = if end < bytes.len() { end + 1 } else { end };
	}
	map
}

// Rows refer to each other as `$<id>` or `$L<id>`; `$$` escapes a literal dollar.
pub fn resolve(value: Value, rows: &BTreeMap<String, Value>, depth: u16) -> Value {
	if depth > 128 {
		return Value::Null;
	}
	match value {
		Value::String(text) => {
			if text.starts_with("$$") {
				Value::String(text[1..].into())
			} else if let Some(rest) = text.strip_prefix('$') {
				let id = rest.strip_prefix('L').unwrap_or(rest);
				if !id.is_empty()
					&& id.bytes().all(|b| b.is_ascii_hexdigit())
					&& let Some(row) = rows.get(id)
				{
					if let Value::String(text) = row {
						return Value::String(text.clone());
					}
					return resolve(row.clone(), rows, depth + 1);
				}
				Value::String(text)
			} else {
				Value::String(text)
			}
		}
		Value::Array(items) => Value::Array(
			items
				.into_iter()
				.map(|item| resolve(item, rows, depth + 1))
				.collect(),
		),
		Value::Object(object) => Value::Object(
			object
				.into_iter()
				.map(|(key, item)| (key, resolve(item, rows, depth + 1)))
				.collect(),
		),
		other => other,
	}
}

// Inline HTML pages carry the same rows as `self.__next_f.push` script chunks.
pub fn decode_document(doc: &Document) -> Option<Value> {
	let mut flight = String::new();
	for data in doc
		.select("script:not([src])")
		.into_iter()
		.flatten()
		.filter_map(|script| script.data().or_else(|| script.html()))
	{
		let Some(chunk) = data.trim().strip_prefix("self.__next_f.push(") else {
			continue;
		};
		if let Some(Ok((1, text))) = serde_json::Deserializer::from_str(chunk)
			.into_iter::<(u8, String)>()
			.next()
		{
			flight.push_str(&text);
		}
	}
	from_flight(&flight)
}

pub fn from_flight(flight: &str) -> Option<Value> {
	let rows = rows(flight);
	let root = rows.get("0")?.clone();
	Some(resolve(root, &rows, 0))
}

pub fn walk<'a>(value: &'a Value, visit: &mut impl FnMut(&'a Value)) {
	visit(value);
	match value {
		Value::Array(items) => {
			for item in items {
				walk(item, visit);
			}
		}
		Value::Object(object) => {
			for item in object.values() {
				walk(item, visit);
			}
		}
		_ => {}
	}
}

pub fn find(root: &Value, predicate: impl Fn(&Value) -> bool) -> Vec<&Value> {
	let mut found = Vec::new();
	walk(root, &mut |value| {
		if predicate(value) {
			found.push(value);
		}
	});
	found
}

pub fn strings(value: &Value) -> Vec<String> {
	let mut out = Vec::new();
	walk(value, &mut |item| {
		if let Some(text) = item.as_str() {
			out.push(text.into());
		}
	});
	out
}

#[cfg(test)]
mod tests {
	use super::*;
	use aidoku_test::aidoku_test;

	#[aidoku_test]
	fn resolves_rows_and_text_rows() {
		let flight = "0:[\"$\",\"div\",null,{\"ref\":\"$L1\",\"label\":\"$$dollars\"}]\n1:[\"$\",\"span\",null,{\"text\":\"$2\"}]\n2:T5,hello";
		let root = from_flight(flight).expect("root missing");
		let array = root.as_array().expect("root is not an array");
		let props = array[3].as_object().expect("props missing");
		assert_eq!(props.get("label").and_then(Value::as_str), Some("$dollars"));
		let child = props
			.get("ref")
			.and_then(Value::as_array)
			.expect("missing ref");
		assert_eq!(child[3].get("text").and_then(Value::as_str), Some("hello"));
	}

	#[aidoku_test]
	fn reads_rsc_lines() {
		let flight = "0:{\"b\":\"id\"}\n1:T3,abc\n2:null\n";
		let rows = rows(flight);
		assert_eq!(
			rows.get("0")
				.and_then(|v| v.get("b"))
				.and_then(Value::as_str),
			Some("id")
		);
		assert_eq!(rows.get("1").and_then(Value::as_str), Some("abc"));
		assert_eq!(rows.get("2"), Some(&Value::Null));
	}
}
