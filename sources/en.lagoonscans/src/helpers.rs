use aidoku::alloc::String;

/// Titles mix straight and curly apostrophes, so neither counts.
pub fn search_text(text: &str) -> String {
	text.to_lowercase().replace(['\'', '’'], "")
}

/// The site writes a few genres in lowercase. A tapped tag has to match its filter option exactly.
pub fn genre_name(name: &str) -> String {
	let mut chars = name.chars();
	match chars.next() {
		Some(first) if first.is_lowercase() => first.to_uppercase().chain(chars).collect(),
		_ => name.into(),
	}
}
