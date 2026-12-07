use crate::models::Pick;
use aidoku::{
	alloc::{String, Vec},
	imports::html::Document,
};

fn decode(page: &Document) -> String {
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

pub fn picks(page: &Document) -> Vec<Pick> {
	const PROPERTY: &str = r#""picks":"#;
	let flight = decode(page);
	flight
		.match_indices(PROPERTY)
		.find_map(|(start, _)| {
			serde_json::Deserializer::from_str(&flight[start + PROPERTY.len()..])
				.into_iter::<Vec<Pick>>()
				.next()?
				.ok()
				.filter(|picks| !picks.is_empty())
		})
		.unwrap_or_default()
}
