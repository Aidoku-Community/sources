use crate::{
	models::{ApiResponse, Detail, Reader, Title, TitleList},
	rsc, settings,
};
use aidoku::{
	Manga, MangaPageResult, Page, PageContent, Result,
	alloc::{String, Vec, format, string::ToString},
	helpers::uri::QueryParameters,
	imports::net::{Request, Response},
	prelude::*,
};
use core::iter::once;
use serde::de::DeserializeOwned;

pub const BASE_URL: &str = "https://lgbtoon.com";
const PAGE_SIZE: u8 = 24;
const MAX_CHAPTER_FALLBACKS: usize = 3;

pub const SORTS: [&str; 5] = [
	"chapter_updated_at:desc",
	"views_7d:desc",
	"created_at:desc",
	"views_total:desc",
	"follows_total:desc",
];

pub struct SearchParams {
	pub query: Option<String>,
	pub sort: &'static str,
	pub types: Vec<String>,
	pub subgenre: Option<String>,
	pub included_tags: Vec<String>,
	pub excluded_tags: Vec<String>,
	pub author: Option<String>,
	pub keywords: Option<String>,
	pub excluded_creators: Vec<String>,
}

impl SearchParams {
	pub fn new(query: Option<String>) -> Self {
		Self {
			query,
			sort: SORTS[0],
			types: settings::format().into_iter().collect(),
			subgenre: settings::subgenre(),
			included_tags: Vec::new(),
			excluded_tags: settings::excluded_tags(),
			author: None,
			keywords: None,
			excluded_creators: settings::excluded_creators(),
		}
	}

	pub fn sorted(sort: &'static str) -> Self {
		Self {
			sort,
			..Self::new(None)
		}
	}

	pub fn url(&self, page: i32, limit: u8) -> String {
		let mut query = QueryParameters::new();
		if self.query.is_some() {
			query.push("keyword", self.query.as_deref());
		}
		if !self.types.is_empty() {
			query.push_encoded("type", Some(&self.types.join(",")));
		}
		if let Some(subgenre) = self.subgenre.as_deref().filter(|s| !s.is_empty()) {
			query.push_encoded("demographics", Some(subgenre));
		}
		if !self.included_tags.is_empty() {
			query.push("tag", Some(&self.included_tags.join(",")));
		}
		if !self.excluded_tags.is_empty() {
			query.push("genres_ex", Some(&self.excluded_tags.join(",")));
		}
		if let Some(author) = self
			.author
			.as_deref()
			.map(str::trim)
			.filter(|s| !s.is_empty())
		{
			query.push("author", Some(author));
		}
		if let Some(keywords) = self
			.keywords
			.as_deref()
			.map(str::trim)
			.filter(|s| !s.is_empty())
		{
			query.push("keywords", Some(keywords));
		}
		query.push_encoded("sort", Some(self.sort));
		query.push_encoded("page", Some(&page.to_string()));
		query.push_encoded("limit", Some(&limit.to_string()));
		format!("{BASE_URL}/api/titles?{query}")
	}

	pub fn request(&self, page: i32, limit: u8) -> Result<Request> {
		Ok(Request::get(self.url(page, limit))?
			.header("Accept", "application/json")
			.header("Referer", &format!("{BASE_URL}/")))
	}

	pub fn titles(&self, response: Response) -> Result<(Vec<Title>, bool)> {
		let list = parse::<ApiResponse<TitleList>>(response)?.data;
		let more = list.page < list.total_pages;
		let asked_author = self
			.author
			.as_deref()
			.map(|name| name.trim().to_lowercase())
			.filter(|name| !name.is_empty());
		let titles = list
			.items
			.into_iter()
			.filter(|title| {
				self.excluded_creators.is_empty()
					|| asked_author
						.as_deref()
						.is_some_and(|asked| title.has_creator(asked))
					|| !title.by_any_creator(&self.excluded_creators)
			})
			.collect();
		Ok((titles, more))
	}

	pub fn page(&self, page: i32) -> Result<MangaPageResult> {
		let (titles, has_next_page) = self.titles(self.request(page, PAGE_SIZE)?.send()?)?;
		Ok(MangaPageResult {
			entries: titles
				.into_iter()
				.filter_map(|title| Manga::try_from(title).ok())
				.collect(),
			has_next_page,
		})
	}
}

pub fn parse_path(url: &str) -> Option<(&str, Option<&str>)> {
	let path = url.strip_prefix(BASE_URL)?.strip_prefix("/title/")?;
	let path = path.split(['?', '#']).next()?.trim_end_matches('/');
	match path.split_once("/chapter/") {
		Some((slug, id)) if !slug.is_empty() && !id.is_empty() => Some((slug, Some(id))),
		None if !path.is_empty() && !path.contains('/') => Some((path, None)),
		_ => None,
	}
}

pub fn detail(slug: &str) -> Result<Detail> {
	rsc::extract(
		&rsc::fetch(&format!("/title/{slug}"))?,
		&["synopsisHtml", "chapters"],
	)
	.ok_or_else(|| error!("LGBToon did not return this series"))
}

pub fn pages(slug: &str, chapter_id: &str) -> Result<Vec<Page>> {
	let flight = rsc::fetch(&format!("/title/{slug}/chapter/{chapter_id}"))?;
	let mut reader: Reader = rsc::extract(&flight, &["chapterId", "initialPages"])
		.ok_or_else(|| error!("LGBToon did not return this chapter"))?;

	// An upload the site hasn't loaded yet opens another chapter, while its number opens one that is
	// ready. Either can answer with another language or chapter, so accept only this one's uploads.
	if reader.chapter_id != chapter_id {
		let chapters = rsc::extract::<Detail>(&flight, &["synopsisHtml", "chapters"])
			.map(|detail| detail.chapters)
			.unwrap_or_default();
		let target = chapters
			.iter()
			.find(|item| item.id == chapter_id)
			.ok_or_else(|| error!("LGBToon no longer lists this chapter"))?;
		let uploads: Vec<&str> = chapters
			.iter()
			.filter(|item| item.is_same_chapter(target))
			.map(|item| item.id.as_str())
			.collect();
		if !uploads.contains(&reader.chapter_id.as_str()) {
			let number = target.number.to_string();
			let others = uploads.iter().copied().filter(|id| *id != chapter_id);
			reader = once(number.as_str())
				.chain(others.take(MAX_CHAPTER_FALLBACKS))
				.find_map(|path| {
					let flight = rsc::fetch(&format!("/title/{slug}/chapter/{path}")).ok()?;
					rsc::extract::<Reader>(&flight, &["chapterId", "initialPages"])
						.filter(|reader| uploads.contains(&reader.chapter_id.as_str()))
				})
				.ok_or_else(|| error!("LGBToon opened another chapter in place of this one"))?;
		}
	}

	if reader.initial_pages.is_empty()
		|| reader.initial_pages.iter().any(|url| url.trim().is_empty())
	{
		bail!("This chapter has missing pages");
	}
	Ok(reader
		.initial_pages
		.into_iter()
		.map(|url| Page {
			content: PageContent::url(url),
			..Default::default()
		})
		.collect())
}

pub fn ok(response: Response) -> Result<Response> {
	let status = response.status_code();
	if !(200..300).contains(&status) {
		bail!("LGBToon returned status {status}");
	}
	Ok(response)
}

fn parse<T: DeserializeOwned>(response: Response) -> Result<T> {
	ok(response)?.get_json_owned()
}
