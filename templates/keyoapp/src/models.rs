use aidoku::alloc::{String, Vec};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct SearchResponse {
	pub html: String,
	pub has_more: bool,
}

#[derive(Deserialize)]
pub struct ChaptersResponse {
	pub rows_html: String,
}

#[derive(Deserialize)]
pub struct ReaderPage {
	pub path: String,
}

#[derive(Deserialize)]
pub struct LivewireResponse {
	pub components: Vec<LivewireComponent>,
}

#[derive(Deserialize)]
pub struct LivewireComponent {
	pub effects: LivewireEffects,
}

#[derive(Deserialize)]
pub struct LivewireEffects {
	pub html: String,
}
