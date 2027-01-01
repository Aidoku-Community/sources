use aidoku::{
	alloc::{String, Vec},
	imports::defaults::defaults_get,
};

pub const CONTENT_LEVELS: [&str; 4] = ["teen", "mature", "explicit", "unrated"];

pub fn content_levels() -> Vec<String> {
	defaults_get::<Vec<String>>("contentLevels")
		.unwrap_or_else(|| CONTENT_LEVELS.map(Into::into).into())
}

pub fn hide_locked() -> bool {
	defaults_get::<bool>("hideLocked").unwrap_or(true)
}
