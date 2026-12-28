use aidoku::{
	alloc::{String, string::ToString},
	imports::html::Document,
};
use serde::de::DeserializeOwned;

pub fn decode(page: &Document) -> String {
	let mut flight = String::new();
	// A record can span several script chunks.
	for data in page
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
	flight
}

// The first value under `property` that reads as `T`; other components reuse the short names.
pub fn extract<T: DeserializeOwned>(flight: &str, property: &str) -> Option<T> {
	flight.match_indices(property).find_map(|(start, _)| {
		serde_json::Deserializer::from_str(&flight[start + property.len()..])
			.into_iter()
			.next()?
			.ok()
	})
}

// Long strings are sent as `$<id>`, with the text in its own `<id>:T<hex length>,<text>` row.
pub fn resolve(flight: &str, value: String) -> Option<String> {
	let Some(id) = value.strip_prefix('$') else {
		return Some(value);
	};
	let row = [id, ":T"].concat();
	flight.match_indices(&row).find_map(|(start, _)| {
		let (length, text) = flight[start + row.len()..].split_once(',')?;
		text.get(..usize::from_str_radix(length, 16).ok()?)
			.map(ToString::to_string)
	})
}
