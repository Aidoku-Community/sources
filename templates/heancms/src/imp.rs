use crate::{
	Params,
	helpers::{adult_path, browse_page, fetch, manga_url, text_page},
	home,
	models::{Reader, Series, SeriesChapter},
	settings,
};
use aidoku::{
	Chapter, DeepLinkResult, FilterValue, HomeLayout, ImageResponse, Listing, Manga,
	MangaPageResult, Page, PageContent, PageContext, Result,
	alloc::{String, Vec, string::ToString},
	helpers::uri::QueryParameters,
	imports::{canvas::ImageRef, std::send_partial_result},
	prelude::*,
};

pub trait Impl {
	fn new() -> Self;

	fn params(&self) -> Params;

	fn get_search_manga_list(
		&self,
		params: &Params,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		let mut sort = 0;
		let mut reversed = false;
		let mut author = None;
		let mut tags = Vec::new();
		let mut excluded_tags = Vec::new();
		let mut qs = QueryParameters::new();
		for filter in filters {
			match filter {
				FilterValue::Sort {
					index, ascending, ..
				} => {
					sort = index as usize;
					reversed = ascending;
				}
				// The site's search box also finds authors
				FilterValue::Text { id, value } if id == "author" => author = Some(value),
				FilterValue::Text { id, value } => qs.push(&id, Some(&value)),
				FilterValue::Select { id, value } if !value.is_empty() => {
					qs.push_encoded(&id, Some(&value));
				}
				FilterValue::MultiSelect {
					included, excluded, ..
				} => {
					tags.extend(included);
					excluded_tags.extend(excluded);
				}
				FilterValue::Check { id, value: 1 } => qs.push_encoded(&id, Some("true")),
				FilterValue::Range { id, from, to } => {
					for (name, bound) in id.split(',').zip([from, to]) {
						if let Some(bound) = bound {
							qs.push_encoded(name, Some(&bound.to_string()));
						}
					}
				}
				_ => {}
			}
		}
		if let Some((order_by, order)) = params.sorts.get(sort) {
			qs.push_encoded("orderBy", Some(order_by));
			qs.push_encoded("order", Some(if reversed { "asc" } else { order }));
		}
		for (name, tags) in [("tags_ids", &tags), ("excluded_tags_ids", &excluded_tags)] {
			if !tags.is_empty() {
				qs.push(name, Some(&format!("[{}]", tags.join(","))));
			}
		}
		if let Some(query) = query.or(author) {
			qs.push("query_string", Some(&query));
		}
		qs.push_encoded("page", Some(&page.to_string()));
		qs.push_encoded("perPage", Some("20"));
		// A search for an adult tag overrides the setting
		let wants_adult = params
			.adult_tags
			.is_some_and(|adult| adult.split(',').any(|id| tags.iter().any(|tag| tag == id)));
		let adult_path = adult_path(params).filter(|_| !wants_adult);
		browse_page(params, &qs, page, adult_path)
	}

	fn get_manga_list(
		&self,
		params: &Params,
		listing: Listing,
		page: i32,
	) -> Result<MangaPageResult> {
		let mut qs = QueryParameters::new();
		if listing.id != "latest" {
			qs.push_encoded("series_type", Some(&listing.id));
		}
		qs.push_encoded("orderBy", Some("latest"));
		qs.push_encoded("order", Some("desc"));
		qs.push_encoded("page", Some(&page.to_string()));
		qs.push_encoded("perPage", Some("24"));
		browse_page(params, &qs, page, adult_path(params))
	}

	fn get_manga_update(
		&self,
		params: &Params,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		if needs_details {
			let series: Series = fetch(params, &format!("/series/{}", manga.key))?;
			manga.copy_from(series.into_details(params));
			if needs_chapters {
				send_partial_result(&manga);
			}
		}
		if needs_chapters {
			let url = manga_url(params, &manga.key);
			manga.chapters = Some(
				self.get_chapters(params, &manga.key)?
					.into_iter()
					.map(Chapter::from)
					.map(|chapter| Chapter {
						url: Some(format!("{url}/{}", chapter.key)),
						..chapter
					})
					.collect(),
			);
		}
		Ok(manga)
	}

	fn get_chapters(&self, params: &Params, slug: &str) -> Result<Vec<SeriesChapter>> {
		let mut chapters: Vec<SeriesChapter> = fetch(params, &format!("/chapter/all/{slug}"))?;
		if !settings::show_locked() {
			chapters.retain(|chapter| chapter.price == 0);
		}
		Ok(chapters)
	}

	fn get_page_list(&self, params: &Params, manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let Reader {
			paywall,
			chapter: content,
		} = fetch(params, &format!("/chapter/{}/{}", manga.key, chapter.key))?;
		if paywall {
			bail!("This chapter is locked on the site");
		}
		if let Some(images) = content
			.chapter_data
			.and_then(|data| data.images)
			.filter(|images| !images.is_empty())
		{
			if images.iter().any(String::is_empty) {
				bail!("This chapter is missing a page");
			}
			return Ok(images
				.into_iter()
				.map(|url| Page {
					content: PageContent::url(url),
					..Default::default()
				})
				.collect());
		}
		match content.chapter_content.filter(|html| !html.is_empty()) {
			Some(html) => text_page(&html),
			None => text_page(&self.get_rendered_text(&format!(
				"{}/{}",
				manga_url(params, &manga.key),
				chapter.key
			))?),
		}
	}

	// The HTML of a chapter whose text only the site's reader can show
	fn get_rendered_text(&self, _url: &str) -> Result<String> {
		bail!("This chapter has no pages");
	}

	fn process_page_image(
		&self,
		_params: &Params,
		response: ImageResponse,
		_context: Option<PageContext>,
	) -> Result<ImageRef> {
		Ok(response.image)
	}

	fn get_home(&self, params: &Params) -> Result<HomeLayout> {
		home::get_home(params)
	}

	fn handle_deep_link(&self, params: &Params, url: String) -> Result<Option<DeepLinkResult>> {
		let Some(path) = url
			.strip_prefix(params.base_url)
			.and_then(|path| path.strip_prefix("/series/"))
			.and_then(|path| path.split(['?', '#']).next())
		else {
			return Ok(None);
		};
		let mut segments = path
			.strip_prefix("novels/")
			.unwrap_or(path)
			.split('/')
			.filter(|segment| !segment.is_empty())
			.map(String::from);
		Ok(segments.next().map(|manga_key| match segments.next() {
			Some(key) => DeepLinkResult::Chapter { manga_key, key },
			None => DeepLinkResult::Manga { key: manga_key },
		}))
	}
}
