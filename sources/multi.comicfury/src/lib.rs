#![no_std]
use aidoku::{
	Chapter, ContentRating, DeepLinkHandler, DeepLinkResult, FilterValue, Listing, ListingProvider,
	Manga, MangaPageResult, MangaStatus, Page, PageContent, Result, Source, Viewer,
	alloc::{String, Vec, string::ToString},
	helpers::{element::ElementHelpers, uri::QueryParameters},
	imports::{defaults::defaults_get, net::Request, std::send_partial_result},
	prelude::*,
};

mod helpers;

const BASE_URL: &str = "https://comicfury.com";

struct ComicFury;

impl Source for ComicFury {
	fn new() -> Self {
		Self
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		let mut params = QueryParameters::new();
		params.push("vr", Some("1"));
		params.push("query", Some(&query.unwrap_or_default()));
		params.push("page", Some(&page.to_string()));
		if let Some(language) = defaults_get::<String>("language") {
			params.push("language", Some(&language));
		}

		let mut tags = Vec::new();
		for filter in filters {
			match filter {
				FilterValue::Sort { index, .. } => params.push("sort", Some(&index.to_string())),
				// tags tapped in the app are sent as a genre
				FilterValue::Select { id, value } if id == "genre" => tags.push(value),
				FilterValue::Select { id, value } => params.push(&id, Some(&value)),
				FilterValue::MultiSelect { included, .. } => tags.extend(included),
				FilterValue::Text { value, .. } if !value.trim().is_empty() => tags.push(value),
				_ => {}
			}
		}
		if !tags.is_empty() {
			params.push("tags", Some(&tags.join(",")));
		}

		let html = Request::get(format!("{BASE_URL}/search.php?{params}"))?.html()?;
		// the site drops tags it doesn't know, and lists every comic when none are left
		if !tags.is_empty()
			&& html
				.select_first("input[name=tags]")
				.is_some_and(|input| input.attr("value").is_none())
		{
			return Ok(MangaPageResult::default());
		}

		Ok(MangaPageResult {
			entries: helpers::parse_entries(&html),
			has_next_page: html.select_first(".search-next-page").is_some(),
		})
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		if needs_details {
			let url = format!("{BASE_URL}/comicprofile.php?url={}", manga.key);
			let html = Request::get(&url)?.html()?;
			let texts = |selector: &str| {
				html.select(selector)
					.map(|els| els.filter_map(|el| el.text()).collect::<Vec<_>>())
					.filter(|texts| !texts.is_empty())
			};
			let has_flag = |flags: &[&str]| {
				flags.iter().any(|flag| {
					html.select_first(format!(".profile-flags-small img[src$='/{flag}.png']"))
						.is_some()
				})
			};

			manga.title = html
				.select_first(".phead a")
				.and_then(|el| el.text())
				.ok_or_else(|| error!("Failed to load the comic"))?;
			manga.cover = html
				.select_first(".profile-avatar img:not([src$='.svg'])")
				.and_then(|img| img.attr("abs:src"));
			manga.authors = texts(".usercomics a.authorname");
			manga.tags = texts(".description-tags a")
				.or_else(|| texts(".authorinfo a[href*=combinedquery]"));
			manga.status = match html
				.select_first(".authorinfo:contains(Activity status) .info")
				.and_then(|el| el.text())
				.as_deref()
			{
				Some("Active") => MangaStatus::Ongoing,
				Some("Completed") => MangaStatus::Completed,
				Some("On hiatus") => MangaStatus::Hiatus,
				Some("Discontinued") => MangaStatus::Cancelled,
				_ => MangaStatus::Unknown,
			};
			manga.content_rating = if has_flag(&["n2", "s2"]) {
				ContentRating::NSFW
			} else if has_flag(&["n1", "s1", "v2"]) {
				ContentRating::Suggestive
			} else {
				ContentRating::Safe
			};
			// most chapters are a single page
			manga.viewer = Viewer::Webtoon;
			manga.url = Some(url);

			if let Some(tags) = html.select_first(".description-tags") {
				tags.remove();
			}
			manga.description = html
				.select_first("h2:contains(Webcomic description) + .pccontent")
				.and_then(|el| el.text_with_newlines())
				.map(|text| text.trim().into());

			if needs_chapters {
				send_partial_result(&manga);
			}
		}

		if needs_chapters {
			manga.chapters = Some(helpers::get_chapters(&manga.key)?);
		}

		Ok(manga)
	}

	fn get_page_list(&self, manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let url = format!("{BASE_URL}/read/{}/comics/{}", manga.key, chapter.key);
		// the page also preloads the comics that follow
		let selector = format!("#comic-{} .is--image-segment img", chapter.key);
		let pages = helpers::get_reader_page(&url)?
			.select(selector)
			.map(|images| {
				images
					.filter_map(|img| {
						Some(Page {
							content: PageContent::url(img.attr("abs:src")?),
							..Default::default()
						})
					})
					.collect::<Vec<_>>()
			})
			.unwrap_or_default();
		if pages.is_empty() {
			bail!("No images found, try viewing this page on the comic's website");
		}
		Ok(pages)
	}
}

impl ListingProvider for ComicFury {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		let url = format!("{BASE_URL}/index.php?{}&page={page}", listing.id);
		let html = Request::get(url)?.html()?;
		Ok(MangaPageResult {
			entries: helpers::parse_entries(&html),
			has_next_page: html.select_first("#more-button").is_some(),
		})
	}
}

impl DeepLinkHandler for ComicFury {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		let Some(path) = url.strip_prefix(BASE_URL) else {
			return Ok(None);
		};
		if path.starts_with("/comicprofile.php?") {
			return Ok(helpers::parse_profile_key(path).map(|key| DeepLinkResult::Manga { key }));
		}
		let Some(path) = path
			.split(['?', '#'])
			.next()
			.and_then(|path| path.strip_prefix("/read/"))
		else {
			return Ok(None);
		};

		let mut segments = path.split('/');
		let Some(manga_key) = segments.next().filter(|key| !key.is_empty()) else {
			return Ok(None);
		};
		let manga_key = manga_key.into();
		Ok(Some(match (segments.next(), segments.next()) {
			// "first" and "last" are also valid here
			(Some("comics"), Some(id)) if id.parse::<i32>().is_ok() => DeepLinkResult::Chapter {
				manga_key,
				key: id.into(),
			},
			_ => DeepLinkResult::Manga { key: manga_key },
		}))
	}
}

register_source!(ComicFury, ListingProvider, DeepLinkHandler);
