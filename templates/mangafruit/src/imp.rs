use crate::{
	Featured, Params,
	helpers::{cards, chapters, details, document, html, manga_key, reader_url},
	home,
};
use aidoku::{
	Chapter, DeepLinkResult, FilterValue, HomeLayout, Listing, Manga, MangaPageResult, Page,
	PageContent, Result,
	alloc::{String, Vec, string::ToString},
	helpers::uri::QueryParameters,
	imports::net::Request,
	prelude::*,
};
use core::iter::once;

pub trait Impl {
	/// The site's value for each option of the sort filter, in order.
	const SORTS: &[&str];

	fn new() -> Self;

	fn params(&self) -> Params;

	fn get_search_manga_list(
		&self,
		params: &Params,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		let mut qs = QueryParameters::new();
		if query.is_some() {
			qs.push("q", query.as_deref());
		}
		// The sites disagree on the order of an unsorted list.
		let mut sort = Self::SORTS.first();
		for filter in filters {
			match filter {
				FilterValue::Sort { index, .. } => sort = Self::SORTS.get(index as usize),
				FilterValue::Select { id, value } if !value.is_empty() => {
					qs.push(&id, Some(&value));
				}
				_ => {}
			}
		}
		qs.push_encoded("sort", sort.copied());
		qs.push_encoded("page", Some(&page.to_string()));
		self.parse_list(&format!("{}/browse?{qs}", params.base_url))
	}

	fn get_manga_list(
		&self,
		params: &Params,
		listing: Listing,
		page: i32,
	) -> Result<MangaPageResult> {
		let path = listing.id;
		let separator = if path.contains('?') { '&' } else { '?' };
		self.parse_list(&format!("{}/{path}{separator}page={page}", params.base_url))
	}

	fn parse_list(&self, url: &str) -> Result<MangaPageResult> {
		let html = html(url)?;
		Ok(MangaPageResult {
			entries: cards(html.select("article")),
			has_next_page: html
				.select("nav.pager > a, nav.pagination > a")
				.into_iter()
				.flatten()
				.any(|link| link.text().is_some_and(|text| text.starts_with("Next"))),
		})
	}

	fn get_manga_update(
		&self,
		params: &Params,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let url = format!("{}/title/{}", params.base_url, manga.key);
		let html = html(&url)?;
		if needs_details {
			details(&html, &mut manga)?;
			manga.url = Some(url);
		}
		if needs_chapters {
			manga.chapters = Some(chapters(&html));
		}
		Ok(manga)
	}

	fn get_page_list(&self, params: &Params, manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let pages: Vec<_> = html(&reader_url(params, &manga.key, &chapter.key))?
			.select("img[data-page], img[data-page-image]")
			.into_iter()
			.flatten()
			.map(|img| {
				let url = img.attr("abs:src").ok_or(error!("Page image not found"))?;
				Ok(Page {
					content: PageContent::url(url),
					..Default::default()
				})
			})
			.collect::<Result<_>>()?;
		if pages.is_empty() {
			bail!("No pages found");
		}
		Ok(pages)
	}

	fn get_home(&self, params: &Params) -> Result<HomeLayout> {
		let list = match params.featured {
			Some(Featured::List { path, .. }) => Some(path),
			_ => None,
		};
		let requests = once(params.home_path)
			.chain(list)
			.map(|path| Ok(Request::get(format!("{}{path}", params.base_url))?))
			.collect::<Result<Vec<_>>>()?;
		let mut last_error = None;
		let mut pages = Request::send_all(requests)
			.into_iter()
			.map(|response| document(response?))
			.map(|page| page.map_err(|error| last_error = Some(error)).ok());
		let html = pages.next().flatten();
		let components = home::parse(params, html, pages.next().flatten());
		if components.is_empty() {
			return Err(last_error.unwrap_or_else(|| error!("The home page was empty")));
		}
		Ok(HomeLayout { components })
	}

	fn handle_deep_link(&self, params: &Params, url: String) -> Result<Option<DeepLinkResult>> {
		if let Some(key) = manga_key(&url) {
			return Ok(Some(DeepLinkResult::Manga { key }));
		}
		let Some(path) = url
			.strip_prefix(&*params.base_url)
			.and_then(|path| path.strip_prefix("/read/"))
			.and_then(|path| path.split(['?', '#']).next())
		else {
			return Ok(None);
		};
		if let Some((manga_key, key)) = path.split_once('/') {
			return Ok(Some(DeepLinkResult::Chapter {
				manga_key: manga_key.into(),
				key: key.into(),
			}));
		}
		// Only the reader page names the series.
		let manga_key = html(&url)?
			.select_first("a[href*='/title/']")
			.and_then(|link| manga_key(&link.attr("href")?));
		Ok(manga_key.map(|manga_key| DeepLinkResult::Chapter {
			manga_key,
			key: path.into(),
		}))
	}
}
