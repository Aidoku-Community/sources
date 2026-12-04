use aidoku::alloc::{String, Vec, collections::BTreeMap};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct ChapterData {
	pub s: String,
	pub ct: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LockScript {
	pub manga_id: String,
}

#[derive(Deserialize)]
pub struct LockStatus {
	pub data: LockData,
}

// `locked` holds chapter ids, `unlocked` the locked ones this reader has opened, and `url_map`
// maps each id to its chapter url or slug.
#[derive(Deserialize)]
pub struct LockData {
	pub locked: Vec<u64>,
	#[serde(default)]
	pub unlocked: Vec<u64>,
	pub url_map: BTreeMap<String, String>,
}
