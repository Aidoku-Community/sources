#![no_std]
use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, Home, HomeLayout, ImageRequestProvider,
	Listing, ListingProvider, Manga, MangaPageResult, Page, PageContext, Result, Source,
	alloc::{String, Vec, string::ToString, vec},
	helpers::uri::QueryParameters,
	imports::{html::Html, net::Request},
	prelude::*,
};
use wpcomics::{Cache, Impl, Params, WpComics};

mod helpers;
mod home;
#[cfg(test)]
mod tests;

use helpers::{Wanted, deep_link, manga_key, parse_chapters, parse_list, publish, split_authors};

const BASE_URL: &str = "https://xoxocomic.com";
// Stops a pagination loop if the site ever links a next page back to itself.
const MAX_CHAPTER_PAGES: i32 = 100;

struct XoxoComic;

impl Impl for XoxoComic {
	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: BASE_URL.into(),
			next_page: "ul.pagination a[rel=next], a.next-page",

			// Grid pages use items (an article on Popular), older layouts use rows.
			manga_cell: "div.items .item, li.row",
			manga_cell_title: "h3 a",
			manga_cell_url: "h3 a",
			manga_cell_image: "img",
			manga_cell_no_data: |el| el.select_first("h3 a[href*='/comic/']").is_none(),
			manga_parse_id: manga_key,

			// The heading reads "Spawn Comic".
			manga_details_title_transformer: |title| {
				title
					.strip_suffix(" Comic")
					.map(String::from)
					.unwrap_or(title)
			},
			manga_details_cover: "div.col-image img",
			manga_details_authors: "li.author p.col-xs-8",
			manga_details_authors_transformer: split_authors,
			manga_details_description: "div.detail-content p",
			manga_details_tags: "li.kind p.col-xs-8 a",
			manga_details_tags_splitter: "",
			manga_details_status: "li.status p.col-xs-8",

			manga_page: |params, manga| format!("{}/comic/{}", params.base_url, manga.key),
			manga_viewer_page: "div.page-chapter > img, li.blocks-gallery-item img",
			page_list_page: |params, manga, chapter| {
				format!(
					"{}/comic/{}/{}/all",
					params.base_url, manga.key, chapter.key
				)
			},

			get_search_url: |params, query, page, filters| {
				let mut qs = QueryParameters::new();
				let mut path = String::from("hot-comic");
				if let Some(query) = query {
					qs.push("keyword", Some(&query));
					path = "search-comic".into();
				} else {
					let mut status = None;
					for filter in filters {
						if let FilterValue::Select { id, value } = filter
							&& !value.is_empty()
						{
							match id.as_str() {
								"genre" | "path" => path = value,
								"status" => status = Some(value),
								_ => {}
							}
						}
					}
					// The site has its own pages for status, but none within a genre; the
					// results are narrowed after loading instead.
					if let Some(status) = status
						&& path == "hot-comic"
					{
						path = if status == "2" {
							"completed-comic".into()
						} else {
							"ongoing-comic".into()
						};
					}
				}
				qs.push("page", Some(&page.to_string()));
				Ok(format!("{}/{path}?{qs}", params.base_url))
			},

			..Default::default()
		}
	}

	fn get_home(&self, cache: &mut Cache, params: &Params) -> Result<HomeLayout> {
		let html = self
			.create_request(cache, params, &params.base_url, None)?
			.html()?;
		let components = home::components(&html);
		if components.is_empty() {
			bail!("No comics found on the home page");
		}
		// Publish in stages: the rest of the page, then the banner, then the
		// rankings. Unfinished blocks go out empty, as placeholders, because the
		// app doesn't redraw covers it has already shown.
		let mut components = components;
		let mut banner = home::take_banner(&mut components);
		let mut rails = home::take_rails(&mut components);
		let mut layout = publish(HomeLayout { components })?;

		home::fill_banner(&mut banner);
		home::restore_banner(&mut layout.components, banner);
		let mut layout = publish(layout)?;

		home::fill_rails(&mut rails);
		home::restore_rails(&mut layout.components, rails);
		Ok(layout)
	}

	/// The site's search takes only a keyword, and its genre pages have no status
	/// option, so those two filters are applied to the results.
	fn get_search_manga_list(
		&self,
		cache: &mut Cache,
		params: &Params,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		let wanted = Wanted::new(query.is_some(), &filters);
		let url = (params.get_search_url)(params, query, page, filters)?;
		let html = self.create_request(cache, params, &url, None)?.html()?;
		parse_list(&html, params, &wanted)
	}

	/// The issue list is paginated, which the template doesn't follow.
	fn get_chapter_list(
		&self,
		cache: &mut Cache,
		params: &Params,
		url: String,
	) -> Result<Vec<Chapter>> {
		// The first page is the one the details were just read from.
		let html = Html::parse_with_url(self.cache_manga_page(cache, params, &url)?, &url)?;
		// Dropped so that a later refresh fetches the page again.
		*cache = Cache::default();
		let (mut chapters, mut next) = parse_chapters(&html);
		for _ in 1..MAX_CHAPTER_PAGES {
			let Some(url) = next else { break };
			let html = self.create_request(cache, params, &url, None)?.html()?;
			let (more, following) = parse_chapters(&html);
			chapters.extend(more);
			next = following;
		}
		Ok(chapters)
	}

	fn handle_deep_link(
		&self,
		_cache: &mut Cache,
		_params: &Params,
		url: String,
	) -> Result<Option<DeepLinkResult>> {
		Ok(deep_link(&url))
	}
}

/// The template has no listing support, so this adds it around the template's source.
struct XoxoSource(WpComics<XoxoComic>);

impl Source for XoxoSource {
	fn new() -> Self {
		Self(WpComics::new())
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		self.0.get_search_manga_list(query, page, filters)
	}

	fn get_manga_update(
		&self,
		manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		self.0
			.get_manga_update(manga, needs_details, needs_chapters)
	}

	fn get_page_list(&self, manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		self.0.get_page_list(manga, chapter)
	}
}

impl ListingProvider for XoxoSource {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		let path = FilterValue::Select {
			id: "path".into(),
			value: listing.id,
		};
		self.0.get_search_manga_list(None, page, vec![path])
	}
}

impl Home for XoxoSource {
	fn get_home(&self) -> Result<HomeLayout> {
		self.0.get_home()
	}
}

impl ImageRequestProvider for XoxoSource {
	fn get_image_request(&self, url: String, context: Option<PageContext>) -> Result<Request> {
		self.0.get_image_request(url, context)
	}
}

impl DeepLinkHandler for XoxoSource {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		self.0.handle_deep_link(url)
	}
}

register_source!(
	XoxoSource,
	ListingProvider,
	Home,
	ImageRequestProvider,
	DeepLinkHandler
);
