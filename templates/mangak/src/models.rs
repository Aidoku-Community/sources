use crate::helpers::{content_rating, manga_status};
use aidoku::{
	Chapter, Manga, MangaPageResult, MangaWithChapter, Viewer,
	alloc::{String, Vec, format},
	imports::std::parse_date_with_options,
};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct ApiResponse<T> {
	pub data: T,
}

#[derive(Deserialize)]
pub struct SearchData {
	pub items: Vec<SearchItem>,
	#[serde(default)]
	pagination: Pagination,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Pagination {
	has_next: bool,
}

impl SearchData {
	// The trending feed has no pagination, so it reads as one page
	pub fn into_page(self, base_url: &str) -> MangaPageResult {
		MangaPageResult {
			entries: self
				.items
				.into_iter()
				.filter(SearchItem::is_valid)
				.map(|item| item.into_manga(base_url))
				.collect(),
			has_next_page: self.pagination.has_next,
		}
	}
}

#[derive(Deserialize)]
pub struct MangaData {
	pub title: SearchItem,
}

#[derive(Deserialize)]
pub struct SearchItem {
	pub id: String,
	pub slug: String,
	authors: Option<Vec<Entity>>,
	artists: Option<Vec<Entity>>,
	r#type: Option<Entity>,
	name: String,
	url: String,
	cover: Option<String>,
	summary: Option<String>,
	status: Option<String>,
	genres: Option<Vec<Entity>>,
	#[serde(default)]
	latest_chapters: Vec<ChapterItem>,
}

impl SearchItem {
	pub fn is_valid(&self) -> bool {
		!self.slug.trim().is_empty() && !self.name.trim().is_empty()
	}

	pub fn into_manga(self, base_url: &str) -> Manga {
		Manga {
			url: Some(format!("{base_url}{}", self.url)),
			key: format!("/{}", self.slug),
			title: self.name,
			cover: self.cover,
			..Default::default()
		}
	}

	pub fn into_featured(mut self, base_url: &str) -> Manga {
		let mut tags: Vec<String> = self
			.genres
			.take()
			.unwrap_or_default()
			.into_iter()
			.map(|genre| genre.name)
			.filter(|name| !name.trim().is_empty())
			.collect();
		tags.sort_unstable();
		tags.dedup();
		Manga {
			description: self.summary.take().filter(|summary| !summary.is_empty()),
			content_rating: content_rating(&tags),
			status: manga_status(self.status.take()),
			tags: Some(tags).filter(|tags| !tags.is_empty()),
			..self.into_manga(base_url)
		}
	}

	pub fn into_details(mut self, base_url: &str, key: String, viewer: Option<Viewer>) -> Manga {
		Manga {
			key,
			authors: names(self.authors.take()),
			artists: names(self.artists.take()),
			viewer: viewer.unwrap_or_else(|| {
				match self.r#type.as_ref().map(|kind| kind.name.as_str()) {
					Some("manga") => Viewer::RightToLeft,
					Some("manhwa" | "manhua") => Viewer::Webtoon,
					_ => Viewer::Unknown,
				}
			}),
			..self.into_featured(base_url)
		}
	}

	pub fn into_manga_with_chapter(mut self, base_url: &str) -> Option<MangaWithChapter> {
		let chapter = self
			.latest_chapters
			.drain(..)
			.find_map(|chapter| chapter.into_chapter(None, &self.slug))?;
		Some(MangaWithChapter {
			manga: self.into_manga(base_url),
			chapter,
		})
	}
}

fn names(list: Option<Vec<Entity>>) -> Option<Vec<String>> {
	let mut names = Vec::new();
	for entity in list? {
		let name = entity.name.trim();
		if !name.is_empty() && !names.iter().any(|existing| existing == name) {
			names.push(String::from(name));
		}
	}
	(!names.is_empty()).then_some(names)
}

#[derive(Deserialize)]
pub struct ChapterList {
	pub chapters: Vec<ChapterItem>,
}

#[derive(Deserialize)]
pub struct ChapterItem {
	slug: String,
	url: String,
	name: Option<String>,
	updated_at: Option<String>,
}

impl ChapterItem {
	pub fn into_chapter(self, base_url: Option<&str>, manga: &str) -> Option<Chapter> {
		if self.slug.trim().is_empty() {
			return None;
		}
		let name = self.name.unwrap_or_default();
		let mut words = name.split_whitespace();
		let prefix = words.next();
		let chapter_number = words.next().and_then(|number| number.parse::<f32>().ok());
		let numbered = prefix.is_some_and(|word| word.eq_ignore_ascii_case("chapter"))
			&& chapter_number.is_some()
			&& words.all(|word| word.parse::<f32>().ok() == chapter_number);
		Some(Chapter {
			title: (!numbered && prefix.is_some()).then_some(name),
			chapter_number,
			date_uploaded: self.updated_at.and_then(|date| {
				parse_date_with_options(date, "yyyy-MM-dd'T'HH:mm:ss.SSSXXX", "en_US_POSIX", "UTC")
			}),
			url: base_url.map(|base| format!("{base}{}", self.url)),
			key: format!("/{manga}/{}", self.slug),
			..Default::default()
		})
	}
}

#[derive(Deserialize)]
struct Entity {
	name: String,
}

#[derive(Deserialize)]
pub struct ChapterData {
	pub chapter: ChapterImages,
}

#[derive(Deserialize)]
pub struct ChapterImages {
	pub images: Vec<String>,
}
