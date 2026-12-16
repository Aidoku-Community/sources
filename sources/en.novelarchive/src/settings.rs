use aidoku::{
	alloc::{String, Vec},
	imports::defaults::defaults_get,
};

// Rated 17+, so adult novels are hidden by default.
pub fn hide_adult() -> bool {
	defaults_get::<bool>("hideAdult").unwrap_or(true)
}

// Dynamic settings read as unset until the settings page first opens.
pub fn hidden_genres() -> Vec<String> {
	defaults_get("hiddenGenres").unwrap_or_default()
}

pub fn hide_watermark() -> bool {
	defaults_get::<bool>("hideWatermark").unwrap_or(false)
}

pub fn hide_mtl() -> bool {
	defaults_get::<bool>("hideMtl").unwrap_or(false)
}

#[derive(Clone, Copy, PartialEq)]
pub enum ChapterSources {
	Default,
	PreferredSource,
	Archive,
	ArchiveOnly,
}

pub fn chapter_sources() -> ChapterSources {
	match defaults_get::<String>("chapterSources").as_deref() {
		Some("preferredSource") => ChapterSources::PreferredSource,
		Some("archive") => ChapterSources::Archive,
		Some("archiveOnly") => ChapterSources::ArchiveOnly,
		_ => ChapterSources::Default,
	}
}
