#![no_std]
use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, Listing, ListingProvider, Manga,
	MangaPageResult, Page, PageContent, Result, Source,
	alloc::{String, Vec, vec},
	imports::{net::Request, std::send_partial_result},
	prelude::*,
};
use core::cell::RefCell;

mod helpers;
mod home;
mod models;
mod search;

use helpers::{
	POST_PAGE_SIZE, chapter_posts, escape_markdown, get_json, name_to_key, paragraphs,
	posts_request,
};
use models::{Novel, NovelDetails, Post};
use search::{Search, sort_novels};

const BASE_URL: &str = "https://www.mvlempyr.io";
const API_URL: &str = "https://chap.heliosarchive.online/wp-json/wp/v2";
const PAGE_SIZE: usize = 20;
const CATALOGUE_PAGE_SIZE: usize = 10_000;

struct Mvlempyr {
	// The site has no search endpoint, so its own search filters the whole catalogue too
	catalogue: RefCell<Vec<Novel>>,
}

impl Mvlempyr {
	fn load_catalogue(&self) -> Result<()> {
		let mut catalogue = self.catalogue.borrow_mut();
		if catalogue.is_empty() {
			let mut novels = Vec::new();
			for page in 1.. {
				let batch: Vec<Novel> = get_json(&format!(
					"/mvl-novels?per_page={CATALOGUE_PAGE_SIZE}&page={page}"
				))?;
				let is_last = batch.len() < CATALOGUE_PAGE_SIZE;
				novels.extend(batch);
				if is_last {
					break;
				}
			}
			*catalogue = novels;
		}
		Ok(())
	}

	fn browse(
		&self,
		page: i32,
		sort: &str,
		keep: impl Fn(&Novel) -> bool,
	) -> Result<MangaPageResult> {
		self.load_catalogue()?;
		let catalogue = self.catalogue.borrow();
		let mut novels: Vec<&Novel> = catalogue.iter().filter(|novel| keep(novel)).collect();
		sort_novels(&mut novels, sort);
		let end = page as usize * PAGE_SIZE;
		Ok(MangaPageResult {
			has_next_page: novels.len() > end,
			entries: novels
				.into_iter()
				.skip(end - PAGE_SIZE)
				.take(PAGE_SIZE)
				.map(Into::into)
				.collect(),
		})
	}

	fn novel(&self, key: &str) -> Result<NovelDetails> {
		let by_slug = |slug: &str| {
			get_json::<Vec<NovelDetails>>(&format!("/mvl-novels?slug={slug}"))
				.map(|mut novels| novels.pop())
		};
		if let Some(novel) = by_slug(key)? {
			return Ok(novel);
		}
		// Updates take the key from the name, which a few slugs don't follow
		self.load_catalogue()?;
		self.catalogue
			.borrow()
			.iter()
			.find(|novel| name_to_key(&novel.name) == key)
			.and_then(|novel| by_slug(&novel.slug).transpose())
			.ok_or(error!("MVLEMPYR doesn't list this novel"))?
	}
}

fn new_arrivals(page: i32) -> Result<MangaPageResult> {
	let novels: Vec<Novel> = get_json(&format!("/mvl-novels?per_page={PAGE_SIZE}&page={page}"))?;
	Ok(MangaPageResult {
		has_next_page: novels.len() == PAGE_SIZE,
		entries: novels.iter().map(Into::into).collect(),
	})
}

fn latest(page: i32) -> Result<MangaPageResult> {
	let posts: Vec<Post> = posts_request("", page)?.json_owned()?;
	Ok(MangaPageResult {
		has_next_page: posts.len() == POST_PAGE_SIZE,
		entries: home::updates(posts)
			.into_iter()
			.map(|update| update.manga)
			.collect(),
	})
}

impl Source for Mvlempyr {
	fn new() -> Self {
		Self {
			catalogue: RefCell::default(),
		}
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		let search = Search::new(query, filters);
		if search == Search::default() {
			return new_arrivals(page);
		}
		self.browse(page, search.sort, |novel| search.matches(novel))
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let details = self.novel(&manga.key)?;
		let novel_code = details.novel.novel_code;
		if needs_details {
			manga.copy_from(Manga {
				key: manga.key.clone(),
				..details.into()
			});
			if needs_chapters {
				send_partial_result(&manga);
			}
		}
		if needs_chapters {
			manga.chapters = Some(
				chapter_posts(novel_code)?
					.into_iter()
					.map(Into::into)
					.collect(),
			);
		}
		Ok(manga)
	}

	fn get_page_list(&self, _manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let paragraphs: Vec<String> = Request::get(format!("{BASE_URL}/chapter/{}", chapter.key))?
			.html()?
			.select_first("#chapter")
			.and_then(|chapter| chapter.html())
			.map(|html| paragraphs(&html))
			.unwrap_or_default()
			.iter()
			.map(|paragraph| escape_markdown(paragraph))
			.collect();
		if paragraphs.is_empty() {
			bail!("This chapter has no text");
		}
		Ok(vec![Page {
			content: PageContent::text(paragraphs.join("\n\n")),
			..Default::default()
		}])
	}
}

impl ListingProvider for Mvlempyr {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		match listing.id.as_str() {
			"latest" => latest(page),
			"new_arrivals" => new_arrivals(page),
			"completed" => self.browse(page, "", |novel| novel.status == "Completed"),
			"romance" => self.browse(page, "", |novel| {
				novel.genre.iter().any(|genre| genre == "Romance")
			}),
			_ => bail!("Invalid listing"),
		}
	}
}

impl DeepLinkHandler for Mvlempyr {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		let path = url.split(['?', '#']).next().unwrap_or_default();
		let mut segments = path.split('/').skip(3);
		Ok(match (segments.next(), segments.next()) {
			(Some("novel"), Some(slug)) if !slug.is_empty() => {
				Some(DeepLinkResult::Manga { key: slug.into() })
			}
			(Some("chapter"), Some(key)) if !key.is_empty() => {
				Request::get(format!("{BASE_URL}/chapter/{key}"))?
					.html()?
					.select_first("a[href^='/novel/']")
					.and_then(|link| link.attr("href"))
					.and_then(|href| {
						Some(DeepLinkResult::Chapter {
							manga_key: href.strip_prefix("/novel/")?.into(),
							key: key.into(),
						})
					})
			}
			_ => None,
		})
	}
}

register_source!(Mvlempyr, Home, ListingProvider, DeepLinkHandler);
