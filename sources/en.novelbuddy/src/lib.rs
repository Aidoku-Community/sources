#![no_std]
use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, DynamicFilters, Filter, FilterValue, Listing,
	ListingProvider, Manga, MangaPageResult, MultiSelectFilter, Page, PageContent, Result, Source,
	alloc::{String, Vec, borrow::Cow, vec},
	imports::std::send_partial_result,
	prelude::*,
};

mod helpers;
mod markdown;
mod models;
mod mtl;
mod settings;
mod watermark;

use helpers::{
	apply_settings, build_search_url, chapter_url_matches, fetch_chapter_list, fetch_multi_status,
	filter_by_rating, is_server_status, keeps_status, listing_entries, parse_filters,
	parse_id_from_canonical, request, resolve_slug,
};
use markdown::to_markdown;
use models::{ChapterDetailData, ListData, TitleDetailData, TrendingData};

pub const BASE_URL: &str = "https://novelbuddy.me";
pub const API_URL: &str = "https://api.novelbuddy.me";
pub const USER_AGENT: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_4 like Mac OS X) AppleWebKit/605.1.15 \
	 (KHTML, like Gecko) Version/17.4 Mobile/15E148 Safari/604.1";

struct NovelBuddy;

impl Source for NovelBuddy {
	fn new() -> Self {
		Self
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		let ctx = parse_filters(apply_settings(filters));
		let hide = settings::hide_mtl() && !query.as_deref().is_some_and(mtl::mentions_mtl);

		let all_ratings = ctx.content_rating_filter.as_deref().unwrap_or_default();
		let all_statuses = ctx.status_filter.as_deref().unwrap_or_default();

		if ctx
			.content_rating_filter
			.as_ref()
			.is_some_and(|v| v.is_empty())
			|| ctx.status_filter.as_ref().is_some_and(|v| v.is_empty())
		{
			return Ok(MangaPageResult::default());
		}

		let client_filter = all_statuses.iter().any(|s| !is_server_status(s));
		if all_statuses.len() > 1 && !client_filter {
			return fetch_multi_status(
				&ctx,
				query.as_deref(),
				page,
				all_statuses,
				all_ratings,
				hide,
			);
		}

		let status = if client_filter {
			None
		} else {
			all_statuses.first().map(|s| s.as_str())
		};
		let url = build_search_url(&ctx, query.as_deref(), page, status);
		let data: ListData = request(&url)?;
		let mut entries: Vec<Manga> = data
			.items
			.into_iter()
			.filter(|item| !client_filter || keeps_status(item, all_statuses))
			.map(Manga::from)
			.collect();
		if hide {
			mtl::retain_manga(&mut entries);
		}
		entries = filter_by_rating(entries, all_ratings);
		Ok(MangaPageResult {
			entries,
			has_next_page: data.pagination.has_next,
		})
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		if needs_details {
			let url = format!("{API_URL}/titles/{}", manga.key);
			let data: TitleDetailData = request(&url)?;
			manga.copy_from(data.title.into());
			if needs_chapters {
				send_partial_result(&manga);
			}
		}
		if needs_chapters {
			let mut chapters = fetch_chapter_list(&manga.key)?;
			if settings::hide_mtl() {
				mtl::retain_chapters(&mut chapters);
			}
			manga.chapters = Some(chapters);
		}
		Ok(manga)
	}

	fn get_page_list(&self, manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let url = format!("{API_URL}/titles/{}/chapters/{}", manga.key, chapter.key);
		let data: ChapterDetailData = request(&url)?;
		let mut text = data
			.chapter
			.content
			.as_deref()
			.map(to_markdown)
			.unwrap_or_default();
		if text.is_empty() {
			text.push_str("(empty chapter)");
		}
		Ok(vec![Page {
			content: PageContent::text(text),
			..Default::default()
		}])
	}
}

impl ListingProvider for NovelBuddy {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		// Listings carry no filters, so the saved selections are what applies.
		let ctx = parse_filters(apply_settings(Vec::new()));
		let statuses = ctx.status_filter.unwrap_or_default();
		let ratings = ctx.content_rating_filter.unwrap_or_default();
		match listing.id.as_str() {
			"trending-week" | "trending-today" => {
				let window = listing.id.strip_prefix("trending-").unwrap_or("today");
				let url = format!("{API_URL}/trending/titles?window={window}");
				let data: TrendingData = request(&url)?;
				Ok(MangaPageResult {
					entries: listing_entries(data.items, &statuses, &ratings),
					has_next_page: false,
				})
			}
			"latest" => {
				// The API knows only ongoing and completed, and refuses the rest,
				// so a single one of those goes in the query and keeps the feed
				// populated instead of emptying it.
				let status_param = match statuses.as_slice() {
					[only] if is_server_status(only) => format!("&status={only}"),
					_ => String::new(),
				};
				let url = format!(
					"{API_URL}/titles/search?sort=latest&page={}{status_param}",
					page.max(1)
				);
				let data: ListData = request(&url)?;
				Ok(MangaPageResult {
					entries: listing_entries(data.items, &statuses, &ratings),
					has_next_page: data.pagination.has_next,
				})
			}
			_ => {
				bail!("Unknown listing: {}", listing.id);
			}
		}
	}
}

impl DeepLinkHandler for NovelBuddy {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		let Some(rest) = url.strip_prefix(BASE_URL) else {
			return Ok(None);
		};
		if !rest.is_empty() && !rest.starts_with('/') {
			return Ok(None);
		}
		let path = rest.split(['?', '#']).next().unwrap_or_default();
		let mut segments = path.split('/').filter(|segment| !segment.is_empty());
		let Some(first) = segments.next() else {
			return Ok(None);
		};
		let (manga_key, chapter_slug) = if first == "titles" {
			let series = segments.next().unwrap_or_default();
			let Some(key) = parse_id_from_canonical(&format!("/titles/{series}")) else {
				return Ok(None);
			};
			(key, segments.next().unwrap_or_default())
		} else {
			(resolve_slug(first)?, segments.next().unwrap_or_default())
		};

		if !chapter_slug.is_empty() {
			let chapters = fetch_chapter_list(&manga_key)?;
			if let Some(chapter) = chapters.into_iter().find(|chapter| {
				chapter
					.url
					.as_deref()
					.is_some_and(|url| chapter_url_matches(url, chapter_slug))
			}) {
				return Ok(Some(DeepLinkResult::Chapter {
					manga_key,
					key: chapter.key,
				}));
			}
		}
		Ok(Some(DeepLinkResult::Manga { key: manga_key }))
	}
}

impl DynamicFilters for NovelBuddy {
	fn get_dynamic_filters(&self) -> Result<Vec<Filter>> {
		let genres = helpers::genres()?;
		let (options, ids): (Vec<Cow<'static, str>>, Vec<Cow<'static, str>>) = genres
			.into_iter()
			.map(|genre| (genre.name.into(), genre.slug.into()))
			.unzip();
		Ok(vec![
			MultiSelectFilter {
				id: "genres".into(),
				title: Some("Genres".into()),
				is_genre: true,
				can_exclude: true,
				uses_tag_style: true,
				options,
				ids: Some(ids),
				..Default::default()
			}
			.into(),
		])
	}
}

register_source!(NovelBuddy, ListingProvider, DeepLinkHandler, DynamicFilters);

#[cfg(test)]
mod tests {
	use super::*;
	use aidoku_test::aidoku_test;

	#[aidoku_test]
	fn page_list_returns_text_page() {
		let source = NovelBuddy;
		let manga = Manga {
			key: "VYPGVZ8z".into(),
			..Default::default()
		};
		// Resolve a chapter key from the live list rather than hardcoding
		// one: the site occasionally removes or re-publishes chapters.
		let chapters = fetch_chapter_list(&manga.key).expect("chapter list failed");
		let key = chapters
			.last()
			.map(|c| c.key.clone())
			.expect("no chapters returned");
		let chapter = Chapter {
			key,
			..Default::default()
		};
		let pages = source
			.get_page_list(manga, chapter)
			.expect("get_page_list failed");
		assert_eq!(pages.len(), 1);
		match &pages[0].content {
			PageContent::Text(text) => {
				assert!(!text.is_empty(), "expected non-empty chapter text");
			}
			_ => panic!("expected PageContent::Text"),
		}
	}

	#[aidoku_test]
	fn deep_link_resolves_series() {
		let source = NovelBuddy;
		let result = source
			.handle_deep_link("https://novelbuddy.me/shadow-slave".into())
			.expect("deep link failed")
			.expect("expected Some(DeepLinkResult)");
		match result {
			DeepLinkResult::Manga { key } => assert_eq!(key, "VYPGVZ8z"),
			_ => panic!("expected Manga deep link"),
		}
	}
}
