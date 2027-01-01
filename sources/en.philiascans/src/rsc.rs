use serde::de::DeserializeOwned;

// The first value after `property` that reads as `T`
pub fn extract<T: DeserializeOwned>(flight: &str, property: &str) -> Option<T> {
	flight.match_indices(property).find_map(|(start, _)| {
		serde_json::Deserializer::from_str(&flight[start + property.len()..])
			.into_iter()
			.next()?
			.ok()
	})
}
