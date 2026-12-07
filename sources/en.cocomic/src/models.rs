use aidoku::alloc::{String, Vec};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct Trending {
	pub title: String,
	pub url: String,
	pub cover: Option<String>,
	pub desc: Option<String>,
	pub status: Option<String>,
	#[serde(default)]
	pub tags: Vec<String>,
}
