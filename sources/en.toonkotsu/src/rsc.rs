use crate::api::{BASE_URL, ok};
use aidoku::{
	Result,
	alloc::{String, Vec, format},
	imports::net::{Request, Response},
};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

/// A page's server component payload, which the site sends for the `RSC` header.
pub fn request(path: &str) -> Result<Request> {
	let separator = if path.contains('?') { '&' } else { '?' };
	Ok(Request::get(format!("{BASE_URL}{path}{separator}_rsc"))?
		.header("RSC", "1")
		.header("Referer", &format!("{BASE_URL}/"))
		// Without it the site answers a script that sets it and reloads.
		.header("Cookie", "tkv=1"))
}

/// The payload streams one `id:json` row per line; text rows aren't JSON and are passed over.
pub struct Flight(Vec<Value>);

impl Flight {
	pub fn new(response: Response) -> Result<Self> {
		Ok(ok(response)?.get_string()?.as_str().into())
	}

	pub fn find<T: DeserializeOwned>(
		&self,
		matches: impl Fn(&Map<String, Value>) -> bool,
	) -> Option<T> {
		fn search<'a>(
			value: &'a Value,
			matches: &dyn Fn(&Map<String, Value>) -> bool,
		) -> Option<&'a Value> {
			match value {
				Value::Object(object) if matches(object) => Some(value),
				Value::Object(object) => object.values().find_map(|value| search(value, matches)),
				Value::Array(values) => values.iter().find_map(|value| search(value, matches)),
				_ => None,
			}
		}
		self.0
			.iter()
			.find_map(|row| search(row, &matches))
			.and_then(|value| T::deserialize(value).ok())
	}
}

impl From<&str> for Flight {
	fn from(payload: &str) -> Self {
		let mut rows = Vec::new();
		let mut remaining = payload;
		while let Some((_, row)) = remaining.split_once(':') {
			// A text row gives its length in bytes and ends without a newline, so the next row
			// starts straight after it.
			if let Some((length, text)) = row.strip_prefix('T').and_then(|raw| raw.split_once(','))
				&& let Some(rest) = usize::from_str_radix(length, 16)
					.ok()
					.and_then(|length| text.get(length..))
			{
				remaining = rest.trim_start_matches('\n');
				continue;
			}
			let (line, rest) = row.split_once('\n').unwrap_or((row, ""));
			rows.extend(serde_json::from_str(line).ok());
			remaining = rest;
		}
		Self(rows)
	}
}
