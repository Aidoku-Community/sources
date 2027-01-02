use crate::helpers::{
	content_rating, cover_url, display_title, has_label, manga_url, merge_labels, normalize,
	status, viewer,
};
use aidoku::{
	Chapter, Manga, MangaWithChapter,
	alloc::{String, Vec},
	helpers::string::PlainText,
	imports::std::parse_date_with_options,
	prelude::*,
};
use serde::Deserialize;

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
	#[serde(rename = "ln")]
	LightNovel,
	WebNovel,
	#[serde(other)]
	Comic,
}

impl Kind {
	pub fn from_id(id: &str) -> Option<Self> {
		match id {
			"ln" => Some(Self::LightNovel),
			"webnovel" => Some(Self::WebNovel),
			"comic" => Some(Self::Comic),
			_ => None,
		}
	}
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Metadata {
	pub genres: Vec<String>,
	pub tags: Vec<String>,
	pub aliases: String,
	pub status: String,
}

impl Metadata {
	pub fn labels(&self) -> impl Iterator<Item = &String> + Clone {
		self.genres.iter().chain(&self.tags)
	}

	pub fn has(&self, label: &str) -> bool {
		has_label(self.labels(), &[label])
	}
}

#[derive(Deserialize)]
pub struct Series {
	pub name: String,
	pub kind: Kind,
	// Every volume of a light novel, and the first chapter of anything else
	pub epubs: Vec<String>,
	pub count: u32,
	pub updated: i64,
	#[serde(default)]
	pub views: u32,
	#[serde(default)]
	pub week: u32,
	#[serde(default)]
	pub favorites: u32,
	#[serde(default)]
	pub rating: f32,
	#[serde(default)]
	pub mature: bool,
	#[serde(skip)]
	pub metadata: Metadata,
}

impl Series {
	pub fn is_visible(&self, show_mature: bool, hide_mtl: bool) -> bool {
		(show_mature || !self.mature) && !(hide_mtl && self.metadata.has("MTL"))
	}

	// The site's own ranking, closest first
	pub fn rank(&self, query: &str) -> Option<u8> {
		self.metadata
			.aliases
			.split('\n')
			.chain([self.name.as_str()])
			.filter_map(|name| {
				let name = normalize(name);
				if name == query {
					Some(0)
				} else if name.starts_with(query) {
					Some(1)
				} else {
					name.contains(query).then_some(2)
				}
			})
			.min()
			.or_else(|| {
				self.metadata
					.labels()
					.any(|label| normalize(label).contains(query))
					.then_some(3)
			})
	}

	pub fn manga(&self, label_novels: bool) -> Manga {
		Manga {
			key: self.name.clone(),
			title: display_title(&self.name, self.kind, label_novels),
			cover: self.epubs.first().map(|file| cover_url(&self.name, file)),
			status: status(&self.metadata.status),
			content_rating: content_rating(self.metadata.labels()),
			..Default::default()
		}
	}
}

#[derive(Default, Deserialize)]
pub struct Picks {
	pub series: Vec<String>,
}

#[derive(Default, Deserialize)]
pub struct Updates {
	pub series: Vec<Update>,
}

#[derive(Deserialize)]
pub struct Update {
	pub name: String,
	pub added_volumes: u32,
	pub added_at: String,
}

impl Update {
	// The feed only counts what was added
	pub fn with_manga(self, series: &Series, label_novels: bool) -> Option<MangaWithChapter> {
		let unit = if series.kind == Kind::LightNovel {
			"Volume"
		} else {
			"Chapter"
		};
		let plural = if self.added_volumes == 1 { "" } else { "s" };
		// The fraction is left out at zero
		let date = [
			"yyyy-MM-dd'T'HH:mm:ss.SSSSSSXXX",
			"yyyy-MM-dd'T'HH:mm:ssXXX",
		]
		.iter()
		.find_map(|format| parse_date_with_options(&self.added_at, format, "en_US_POSIX", "UTC"));
		Some(MangaWithChapter {
			manga: series.manga(label_novels),
			chapter: Chapter {
				key: series.epubs.first()?.clone(),
				title: Some(format!("+{} {unit}{plural}", self.added_volumes)),
				date_uploaded: date,
				..Default::default()
			},
		})
	}
}

#[derive(Deserialize)]
pub struct DetailsResponse {
	pub series: Option<Details>,
}

#[derive(Deserialize)]
pub struct Details {
	pub name: String,
	pub content_type: Kind,
	#[serde(default)]
	pub metadata: DetailsMetadata,
	#[serde(default)]
	pub volumes: Vec<VolumeItem>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct DetailsMetadata {
	pub genres: Vec<String>,
	pub tags: Vec<String>,
	pub synopsis: Option<String>,
	pub publication_status: Option<String>,
}

#[derive(Deserialize)]
pub struct VolumeItem {
	pub filename: String,
}

impl Details {
	pub fn into_manga(self, label_novels: bool) -> Manga {
		let Self {
			name,
			content_type: kind,
			metadata,
			volumes,
		} = self;
		let viewer = viewer(kind, &metadata.genres);
		let tags = merge_labels(metadata.genres.into_iter().chain(metadata.tags));
		Manga {
			title: display_title(&name, kind, label_novels),
			cover: volumes
				.first()
				.map(|volume| cover_url(&name, &volume.filename)),
			// Synopses are plain text
			description: metadata
				.synopsis
				.filter(|synopsis| !synopsis.is_empty())
				.map(|synopsis| synopsis.escape_markdown()),
			url: Some(manga_url(&name)),
			content_rating: content_rating(tags.iter()),
			tags: Some(tags),
			status: metadata
				.publication_status
				.as_deref()
				.map(status)
				.unwrap_or_default(),
			viewer,
			key: name,
			..Default::default()
		}
	}
}

// File name, label and date
#[derive(Deserialize)]
pub struct ChapterRows {
	pub rows: Vec<(String, String, String)>,
}

#[derive(Deserialize)]
pub struct ComicPages {
	#[serde(default)]
	pub pages: usize,
	#[serde(default)]
	pub urls: Vec<String>,
	pub error: Option<String>,
}

#[derive(Deserialize)]
pub struct AccountResponse {
	#[serde(default)]
	pub ok: bool,
	pub csrf: Option<String>,
	pub error: Option<String>,
}
