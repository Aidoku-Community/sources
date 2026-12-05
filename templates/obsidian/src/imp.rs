use crate::{
	PAGE_SIZE, Params, SORTS,
	helpers::{
		chapter_path_number, check_response, get_json, image_url, is_expired, manga_slug,
		pasted_slug, request, url_path,
	},
	home,
	models::{Genre, Pages, Series, SeriesDetails},
	settings,
};
use aidoku::{
	Chapter, DeepLinkResult, Filter, FilterValue, HomeLayout, Listing, Manga, MangaPageResult,
	MultiSelectFilter, Page, PageContent, PageContext, Result,
	alloc::{String, Vec, string::ToString, vec},
	helpers::uri::QueryParameters,
	imports::{net::Request, std::current_date},
	prelude::*,
};
use core::cell::RefCell;

fn details(params: &Params, slug: &str) -> Result<Option<SeriesDetails>> {
	let url = format!("{}/api/v1/manga/{slug}", params.base_url);
	let response = request(params, &url)?.send()?;
	if response.status_code() == 404 {
		return Ok(None);
	}
	Ok(Some(check_response(response, &url)?.get_json_owned()?))
}

fn chapter_urls(params: &Params, id: &str) -> Result<Vec<String>> {
	let pages: Pages = get_json(params, &format!("/api/v1/chapters/{id}"))?;
	pages
		.content
		.into_iter()
		.map(|path| image_url(params.base_url, &path))
		.collect()
}

pub fn browse_query(
	query: Option<&str>,
	offset: usize,
	filters: Vec<FilterValue>,
) -> QueryParameters {
	let mut qs = QueryParameters::new();
	qs.push_encoded("limit", Some(&PAGE_SIZE.to_string()));
	qs.push_encoded("offset", Some(&offset.to_string()));
	let mut sort = SORTS[0];
	if query.is_some() {
		qs.push("q", query);
	}
	for filter in filters {
		match filter {
			FilterValue::Sort { index, .. } => {
				sort = SORTS.get(index as usize).copied().unwrap_or(sort);
			}
			FilterValue::Select { id, value } if !value.is_empty() => match id.as_str() {
				"type" | "status" => qs.push_encoded(&id, Some(&value)),
				"genre" => qs.set("genres", Some(&value)),
				_ => {}
			},
			FilterValue::MultiSelect {
				id,
				included,
				excluded,
			} if id == "genres" => {
				for (name, values) in [("genres", included), ("exclude_genres", excluded)] {
					if !values.is_empty() {
						qs.set(name, Some(&values.join(",")));
					}
				}
			}
			FilterValue::Range { id, from, to } if id == "chapters" => {
				for (name, bound) in [("min_chapters", from), ("max_chapters", to)] {
					if let Some(bound) = bound {
						qs.push_encoded(name, Some(&(bound as i64).to_string()));
					}
				}
			}
			FilterValue::Text { id, value }
				if matches!(id.as_str(), "created_after" | "created_before")
					&& !value.is_empty() =>
			{
				qs.push(&id, Some(&value));
			}
			_ => {}
		}
	}
	qs.push_encoded("sort", Some(sort));
	qs
}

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
		if let Some(slug) = query
			.as_deref()
			.and_then(|q| pasted_slug(params.base_url, q))
			&& let Some(details) = details(params, &slug)?
		{
			return Ok(MangaPageResult {
				entries: vec![details.into()],
				has_next_page: false,
			});
		}

		let offset = (page.max(1) as usize - 1) * PAGE_SIZE;
		let url = format!(
			"{}/api/v1/manga?{}",
			params.base_url,
			browse_query(query.as_deref(), offset, filters)
		);
		let response = check_response(request(params, &url)?.send()?, &url)?;
		let total = response
			.get_header("X-Total-Count")
			.and_then(|total| total.parse::<usize>().ok());
		let items: Vec<Series> = response.get_json_owned()?;
		let count = items.len();
		Ok(MangaPageResult {
			entries: items.into_iter().map(Into::into).collect(),
			has_next_page: total.map_or(count >= PAGE_SIZE, |total| {
				count > 0 && offset + count < total
			}),
		})
	}

	fn get_manga_list(
		&self,
		params: &Params,
		listing: Listing,
		page: i32,
	) -> Result<MangaPageResult> {
		if listing.id != SORTS[0] {
			bail!("Unknown listing");
		}
		self.get_search_manga_list(params, None, page, Vec::new())
	}

	fn get_manga_update(
		&self,
		params: &Params,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let slug = manga_slug(&manga.key).ok_or_else(|| error!("Invalid series key"))?;
		let mut details = details(params, &slug)?.ok_or_else(|| error!("Series not found"))?;
		let chapters = core::mem::take(&mut details.chapters);
		if needs_details {
			manga.copy_from(details.into_details(params.base_url));
		}
		if needs_chapters {
			let show_locked = settings::show_locked();
			manga.chapters = Some(
				chapters
					.into_iter()
					.rev()
					.filter(|chapter| show_locked || !chapter.is_locked)
					.map(|chapter| chapter.into_chapter(params.base_url, &slug))
					.collect(),
			);
		}
		Ok(manga)
	}

	fn get_page_list(&self, params: &Params, _manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let urls = chapter_urls(params, &chapter.key)?;
		if urls.is_empty() {
			bail!("Chapter is locked or has no pages");
		}
		// Renews a page's signed link once it expires.
		let mut context = PageContext::new();
		context.insert("chapter".into(), chapter.key);
		Ok(urls
			.into_iter()
			.map(|url| Page {
				content: PageContent::url_context(url, context.clone()),
				..Default::default()
			})
			.collect())
	}

	fn get_home(&self, params: &Params) -> Result<HomeLayout> {
		home::get_home(params)
	}

	fn get_dynamic_filters(&self, params: &Params) -> Result<Vec<Filter>> {
		let genres: Vec<Genre> = get_json(params, "/api/v1/genres")?;
		// Most used first, as the site lists them; some repeat in another case.
		let mut options: Vec<String> = Vec::new();
		for genre in genres {
			let name = genre.title.trim();
			if !name.is_empty() && !options.iter().any(|known| known.eq_ignore_ascii_case(name)) {
				options.push(name.into());
			}
		}
		Ok(vec![
			MultiSelectFilter {
				id: "genres".into(),
				title: Some("Genres".into()),
				is_genre: true,
				can_exclude: true,
				uses_tag_style: true,
				options: options.into_iter().map(Into::into).collect(),
				..Default::default()
			}
			.into(),
		])
	}

	fn get_image_request(
		&self,
		params: &Params,
		renewed: &RefCell<Option<(String, Vec<String>)>>,
		url: String,
		context: Option<PageContext>,
	) -> Result<Request> {
		let mut url = image_url(params.base_url, &url)?;
		let now = current_date();
		if let Some(chapter) = context.as_ref().and_then(|context| context.get("chapter"))
			&& is_expired(&url, now)
		{
			let path = url_path(&url).to_string();
			let fresh = |urls: &[String]| {
				urls.iter()
					.find(|u| url_path(u) == path && !is_expired(u, now))
					.cloned()
			};
			let cached = renewed
				.borrow()
				.as_ref()
				.filter(|(id, _)| id == chapter)
				.and_then(|(_, urls)| fresh(urls));
			url = match cached {
				Some(url) => url,
				None => {
					let urls = chapter_urls(params, chapter)?;
					let url = fresh(&urls).ok_or_else(|| error!("Page not found in chapter"))?;
					*renewed.borrow_mut() = Some((chapter.clone(), urls));
					url
				}
			};
		}
		Ok(Request::get(url)?.header("Referer", &format!("{}/series", params.base_url)))
	}

	fn handle_deep_link(&self, params: &Params, url: String) -> Result<Option<DeepLinkResult>> {
		let Some(rest) = url.strip_prefix(params.base_url) else {
			return Ok(None);
		};
		let mut parts = url_path(rest).trim_matches('/').split('/');
		match (parts.next(), parts.next(), parts.next(), parts.next()) {
			(Some("manga" | "series"), Some(slug), None, None) if !slug.is_empty() => {
				Ok(Some(DeepLinkResult::Manga { key: slug.into() }))
			}
			(Some("manga" | "series"), Some(slug), Some(chapter), None) if !slug.is_empty() => {
				let Some(number) = chapter_path_number(chapter) else {
					return Ok(None);
				};
				let slug: String = slug.into();
				// Chapter links name the number; chapters are keyed by id.
				let id = details(params, &slug)?.and_then(|details| {
					details
						.chapters
						.into_iter()
						.find(|chapter| (chapter.chapter_number - number).abs() < 1e-4)
						.map(|chapter| chapter.id)
				});
				Ok(id.map(|id| DeepLinkResult::Chapter {
					manga_key: slug,
					key: id.to_string(),
				}))
			}
			_ => Ok(None),
		}
	}
}
