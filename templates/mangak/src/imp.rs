use crate::{Params, helpers::*, models::*};
use aidoku::{
	Chapter, DeepLinkResult, FilterValue, HomeComponent, HomeComponentValue, HomeLayout,
	HomePartialResult, Link, Listing, Manga, MangaPageResult, Page, PageContent, PageContext,
	Result,
	alloc::{String, Vec, string::ToString, vec},
	helpers::uri::QueryParameters,
	imports::{net::Request, std::send_partial_result},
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
		if let Some((slug, _)) = query
			.as_deref()
			.map(str::trim)
			.and_then(|url| url.strip_prefix(params.base_url.as_ref()))
			.and_then(parse_link)
			&& let Ok(manga) = manga_details(&params.api_url, slug)
		{
			return Ok(MangaPageResult {
				entries: vec![manga.into_manga(&params.base_url)],
				has_next_page: false,
			});
		}
		let mut qs = QueryParameters::new();
		if query.is_some() {
			qs.push("q", query.as_deref());
		}
		for filter in filters {
			match filter {
				FilterValue::Sort { index, .. } => {
					if let Some(sort) = SORTS.get(index as usize).copied().flatten() {
						qs.push("sort", Some(sort));
					}
				}
				FilterValue::MultiSelect {
					id,
					included,
					excluded,
				} if id == "genres" => {
					for (name, genres) in [("genres", included), ("exclude", excluded)] {
						if !genres.is_empty() {
							qs.push(name, Some(&genres.join(",")));
						}
					}
				}
				FilterValue::MultiSelect { id, included, .. } => {
					qs.push(&id, Some(&included.join(",")));
				}
				// The API answers an empty status or author with a 400
				FilterValue::Select { id, value } | FilterValue::Text { id, value }
					if !value.is_empty() =>
				{
					qs.push(&id, Some(&value));
				}
				FilterValue::Range { from, to, .. } => {
					for (name, bound) in [("min_ch", from), ("max_ch", to)] {
						if let Some(bound) = bound {
							qs.push(name, Some(&(bound as i32).to_string()));
						}
					}
				}
				FilterValue::Check { id, value } if value != 0 => {
					qs.push(&id, Some("true"));
				}
				_ => {}
			}
		}
		qs.push("page", Some(&page.to_string()));
		let response: ApiResponse<SearchData> =
			Request::get(format!("{}/titles/search?{qs}", params.api_url))?.json_owned()?;
		Ok(response.data.into_page(&params.base_url))
	}

	fn get_manga_list(
		&self,
		params: &Params,
		listing: Listing,
		page: i32,
	) -> Result<MangaPageResult> {
		let path = listing_path(&listing.id);
		let response: ApiResponse<SearchData> =
			Request::get(format!("{}/{path}&page={page}", params.api_url))?.json_owned()?;
		Ok(response.data.into_page(&params.base_url))
	}

	fn get_manga_update(
		&self,
		params: &Params,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let (slug, _) = parse_link(&manga.key).ok_or(error!("Invalid manga key"))?;
		let mut details = manga_details(&params.api_url, slug)?;
		let id = core::mem::take(&mut details.id);
		let slug = core::mem::take(&mut details.slug);

		if needs_details {
			let key = core::mem::take(&mut manga.key);
			manga.copy_from(details.into_details(&params.base_url, key, params.viewer_override));
			if needs_chapters {
				send_partial_result(&manga);
			}
		}

		if needs_chapters {
			let response: ApiResponse<ChapterList> =
				Request::get(format!("{}/titles/{id}/chapters", params.api_url))?.json_owned()?;
			manga.chapters = Some(
				response
					.data
					.chapters
					.into_iter()
					.filter_map(|chapter| chapter.into_chapter(Some(&params.base_url), &slug))
					.collect(),
			);
		}

		Ok(manga)
	}

	fn get_page_list(&self, params: &Params, _manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let Some((slug, Some(chapter))) = parse_link(&chapter.key) else {
			bail!("Invalid chapter key");
		};
		let response: ApiResponse<ChapterData> = Request::get(format!(
			"{}/titles/by-slug/{slug}/chapters/{chapter}?include=details",
			params.api_url
		))?
		.json_owned()?;
		let images = response.data.chapter.images;
		if images.is_empty() || images.iter().any(|url| url.trim().is_empty()) {
			bail!("Missing chapter images");
		}
		Ok(images
			.into_iter()
			.map(|url| Page {
				content: PageContent::url(url),
				..Default::default()
			})
			.collect())
	}

	fn get_home(&self, params: &Params) -> Result<HomeLayout> {
		// Row sizes follow the site's own home page
		let rows = [
			("Trending This Week", "trending", ""),
			("Popular Updates", "popular_updates", "&limit=12"),
			("New Manga", "new", "&limit=18"),
			(params.latest_title.as_ref(), "latest", ""),
		];
		let sections =
			[(
				params.featured_title.as_ref(),
				None,
				params.featured_path.to_string(),
			)]
			.into_iter()
			.chain(rows.map(|(title, id, limit)| {
				(title, Some(id), format!("{}{limit}", listing_path(id)))
			}))
			.collect::<Vec<_>>();
		send_partial_result(&HomePartialResult::Layout(HomeLayout {
			components: sections
				.iter()
				.map(|(title, listing, _)| {
					home_component(&params.base_url, title, *listing, Vec::new())
				})
				.collect(),
		}));

		let requests = sections
			.iter()
			.map(|(_, _, path)| Ok(Request::get(format!("{}/{path}", params.api_url))?))
			.collect::<Result<Vec<_>>>()?;
		// Returning the layout drops a failed section's placeholder
		let mut failure = None;
		let components = sections
			.iter()
			.zip(Request::send_all(requests))
			.filter_map(|((title, listing, _), response)| {
				let response = response
					.map_err(Into::into)
					.and_then(|response| response.get_json_owned::<ApiResponse<SearchData>>())
					.map_err(|err| failure = Some(err))
					.ok()?;
				Some(home_component(
					&params.base_url,
					title,
					*listing,
					response.data.items,
				))
			})
			.filter(|component| match &component.value {
				HomeComponentValue::BigScroller { entries, .. } => !entries.is_empty(),
				HomeComponentValue::Scroller { entries, .. } => !entries.is_empty(),
				HomeComponentValue::MangaChapterList { entries, .. } => !entries.is_empty(),
				_ => true,
			})
			.collect::<Vec<_>>();
		if components.is_empty() {
			return Err(failure.unwrap_or_else(|| error!("No home sections available")));
		}
		Ok(HomeLayout { components })
	}

	fn get_image_request(
		&self,
		params: &Params,
		url: String,
		_context: Option<PageContext>,
	) -> Result<Request> {
		Ok(Request::get(url)?.header("Referer", &format!("{}/", params.base_url)))
	}

	fn handle_deep_link(&self, params: &Params, url: String) -> Result<Option<DeepLinkResult>> {
		let Some((manga, chapter)) = url
			.strip_prefix(params.base_url.as_ref())
			.and_then(parse_link)
		else {
			return Ok(None);
		};
		let key = format!("/{manga}");
		Ok(Some(match chapter {
			Some(chapter) => DeepLinkResult::Chapter {
				key: format!("{key}/{chapter}"),
				manga_key: key,
			},
			None => DeepLinkResult::Manga { key },
		}))
	}
}

fn home_component(
	base_url: &str,
	title: &str,
	listing_id: Option<&str>,
	items: Vec<SearchItem>,
) -> HomeComponent {
	let link = listing_id.map(|id| Listing {
		id: id.into(),
		name: title.into(),
		..Default::default()
	});
	let items = items.into_iter().filter(SearchItem::is_valid);
	let value = match listing_id {
		None => HomeComponentValue::BigScroller {
			entries: items.map(|item| item.into_featured(base_url)).collect(),
			auto_scroll_interval: None,
		},
		// The site shows each title's newest chapter in these rows
		Some("popular_updates" | "latest") => HomeComponentValue::MangaChapterList {
			page_size: Some(5),
			entries: items
				.filter_map(|item| item.into_manga_with_chapter(base_url))
				.collect(),
			listing: link,
		},
		Some(_) => HomeComponentValue::Scroller {
			entries: items
				.map(|item| item.into_manga(base_url).into())
				.collect::<Vec<Link>>(),
			listing: link,
		},
	};
	HomeComponent {
		title: Some(title.into()),
		subtitle: None,
		value,
	}
}
