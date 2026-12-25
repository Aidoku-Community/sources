use crate::api::BASE_URL;
use aidoku::{
	AidokuError, Chapter, ContentRating, HashMap, Manga, MangaStatus, MangaWithChapter, Result,
	Viewer,
	alloc::{String, Vec, format, vec},
	imports::std::parse_date_with_options,
	prelude::*,
};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct ApiResponse<T> {
	pub data: T,
	pub pagination: Option<Pagination>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pagination {
	pub page: i32,
	pub total_pages: i32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Home {
	pub spotlight: Vec<Title>,
	pub hot_today: Vec<Title>,
	pub latest_updates: Vec<Title>,
	pub recent_added: Vec<Title>,
	pub sidebar_hot: SidebarHot,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SidebarHot {
	pub all_time: Vec<Title>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Title {
	id: Option<String>,
	title: Option<String>,
	cover: Option<String>,
	#[serde(default)]
	tags: Vec<String>,
	author: Option<String>,
	synopsis: Option<String>,
	status: Option<String>,
	chapter_href: Option<String>,
	latest_chapter_num: Option<f32>,
	updated_at: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Detail {
	id: String,
	slug: String,
	title: String,
	cover_normal: Option<String>,
	author: Option<String>,
	artist: Option<String>,
	#[serde(default)]
	tags: Vec<String>,
	status: Option<String>,
	#[serde(default)]
	adult_content: bool,
	description: Option<String>,
	#[serde(default)]
	pub chapters: Vec<ChapterItem>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterItem {
	#[serde(default)]
	id: String,
	number: String,
	title: Option<String>,
	datetime: Option<String>,
	#[serde(default)]
	pages_count: u32,
	source_name: Option<String>,
	#[serde(default)]
	sources: Vec<Upload>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Upload {
	id: String,
	datetime: Option<String>,
	#[serde(default)]
	pages_count: u32,
	source_name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reader {
	pub id: String,
	pub series_href: String,
	pub pages: Vec<String>,
}

fn status(value: Option<&str>) -> MangaStatus {
	match value.map(str::to_lowercase).as_deref() {
		Some("ongoing") => MangaStatus::Ongoing,
		Some("completed") => MangaStatus::Completed,
		Some("hiatus") => MangaStatus::Hiatus,
		Some("cancelled" | "dropped") => MangaStatus::Cancelled,
		_ => MangaStatus::Unknown,
	}
}

fn rating(adult: bool, tags: &[String], full_tags: bool) -> ContentRating {
	if adult
		|| tags
			.iter()
			.any(|tag| matches!(tag.as_str(), "Adult" | "Smut" | "Hentai"))
	{
		ContentRating::NSFW
	} else if tags
		.iter()
		.any(|tag| matches!(tag.as_str(), "Ecchi" | "Mature" | "Sexual Violence"))
	{
		ContentRating::Suggestive
	} else if full_tags {
		ContentRating::Safe
	} else {
		ContentRating::Unknown
	}
}

fn date(value: &str) -> Option<i64> {
	parse_date_with_options(value, "yyyy-MM-dd'T'HH:mm:ss.SSSXXX", "en_US_POSIX", "UTC")
}

// Series paths end in `<slug>-<id>` and chapter paths in the id alone.
pub fn id(path: &str) -> Option<&str> {
	path.rsplit(['/', '-']).next().filter(|id| !id.is_empty())
}

// Missing credits arrive as placeholders, and credits can repeat across roles.
fn names(value: Option<String>) -> Option<Vec<String>> {
	let mut out: Vec<String> = Vec::new();
	for name in value?.split(',').map(str::trim) {
		if !matches!(name, "" | "Korean Creator" | "Korean Studio")
			&& !out.iter().any(|known| known == name)
		{
			out.push(name.into());
		}
	}
	(!out.is_empty()).then_some(out)
}

impl Title {
	pub fn has_any_tag(&self, tags: &[String]) -> bool {
		self.tags.iter().any(|tag| tags.contains(tag))
	}

	pub fn has_author(&self, lower_name: &str) -> bool {
		self.author.as_deref().is_some_and(|author| {
			author
				.split(',')
				.any(|name| name.trim().to_lowercase() == lower_name)
		})
	}

	pub fn by_any_author(&self, authors: &[String]) -> bool {
		self.author.as_deref().is_some_and(|author| {
			author
				.split(',')
				.any(|name| authors.contains(&name.trim().to_lowercase()))
		})
	}

	pub fn into_featured(mut self) -> Result<Manga> {
		let mut tags = core::mem::take(&mut self.tags);
		let authors = self.author.take();
		let description = self.synopsis.take();
		let content_rating = rating(false, &tags, true);
		let mut manga = Manga::try_from(self)?;
		tags.sort_unstable();
		tags.dedup();
		manga.content_rating = content_rating;
		manga.tags = Some(tags);
		manga.authors = names(authors);
		manga.description = description.filter(|text| !text.trim().is_empty());
		Ok(manga)
	}

	pub fn into_latest(mut self) -> Option<MangaWithChapter> {
		let chapter = Chapter {
			key: id(&self.chapter_href.take()?)?.into(),
			chapter_number: self.latest_chapter_num,
			date_uploaded: self.updated_at.take().as_deref().and_then(date),
			..Default::default()
		};
		Some(MangaWithChapter {
			manga: Manga::try_from(self).ok()?,
			chapter,
		})
	}
}

impl TryFrom<Title> for Manga {
	type Error = AidokuError;

	fn try_from(title: Title) -> Result<Self> {
		let (Some(key), Some(name)) = (
			title.id.filter(|id| !id.is_empty()),
			title.title.filter(|name| !name.trim().is_empty()),
		) else {
			bail!("Series has no key or title");
		};
		let content_rating = rating(false, &title.tags, false);
		Ok(Manga {
			key,
			title: name,
			cover: title.cover,
			status: status(title.status.as_deref()),
			content_rating,
			..Default::default()
		})
	}
}

impl From<Detail> for Manga {
	fn from(detail: Detail) -> Self {
		let mut tags = detail.tags;
		tags.sort_unstable();
		tags.dedup();
		let content_rating = rating(detail.adult_content, &tags, true);
		Manga {
			url: Some(format!(
				"{BASE_URL}/title-detail/{}-{}",
				detail.slug, detail.id
			)),
			key: detail.id,
			title: detail.title,
			cover: detail.cover_normal,
			authors: names(detail.author),
			artists: names(detail.artist),
			// Descriptions are Markdown already, except that a single newline is a line break.
			description: detail
				.description
				.map(|text| text.trim().lines().collect::<Vec<_>>().join("  \n"))
				.filter(|text| !text.is_empty()),
			tags: Some(tags),
			status: status(detail.status.as_deref()),
			content_rating,
			viewer: Viewer::Webtoon,
			..Default::default()
		}
	}
}

pub fn chapter_list(items: Vec<ChapterItem>, blocked: &[String], mode: &str) -> Vec<Chapter> {
	let mut chapters = Vec::new();
	for item in items {
		let number = item.number.trim().parse::<f32>().ok();
		let title = item.title.filter(|title| {
			let rest = title.trim();
			let rest = rest.strip_prefix("Chapter ").unwrap_or(rest);
			!rest.is_empty() && rest.parse::<f32>().ok() != number
		});
		let candidates = if item.sources.is_empty() {
			vec![Upload {
				id: item.id,
				datetime: item.datetime,
				pages_count: item.pages_count,
				source_name: item.source_name,
			}]
		} else {
			item.sources
		};
		let mut uploads: Vec<Upload> = candidates
			.into_iter()
			.filter(|upload| !upload.id.is_empty())
			.filter(|upload| {
				upload
					.source_name
					.as_deref()
					.is_none_or(|name| !blocked.contains(&name.trim().to_lowercase()))
			})
			.collect();
		// Prefer complete uploads over truncated stubs, breaking ties by earliest ObjectId.
		uploads.sort_unstable_by(|a, b| {
			b.pages_count
				.cmp(&a.pages_count)
				.then_with(|| a.id.cmp(&b.id))
		});
		match mode {
			"chapter" => uploads.truncate(1),
			"source" => {
				let mut seen: HashMap<String, ()> = HashMap::new();
				uploads.retain(|upload| match upload.source_name.as_deref() {
					Some(name) => {
						let normalized = name.trim().to_lowercase();
						normalized.is_empty() || seen.insert(normalized, ()).is_none()
					}
					None => true,
				});
			}
			_ => {}
		}
		chapters.extend(uploads.into_iter().map(|upload| Chapter {
			url: Some(format!("{BASE_URL}/chapter-detail/{}", upload.id)),
			key: upload.id,
			title: title.clone(),
			chapter_number: number,
			date_uploaded: upload.datetime.as_deref().and_then(date),
			scanlators: upload.source_name.map(|name| vec![name]),
			..Default::default()
		}));
	}
	chapters
}
