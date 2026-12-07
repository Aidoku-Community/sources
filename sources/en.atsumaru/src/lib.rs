#![no_std]
mod api;
mod filters;
mod helpers;
mod home;
mod models;
mod settings;

use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, Listing, ListingProvider, Manga,
	MangaPageResult, Page, PageContent, Result, Source,
	alloc::{String, Vec, collections::BTreeMap, vec},
	helpers::string::PlainText,
	imports::{
		net::{Request, TimeUnit, set_rate_limit},
		std::{current_date, send_partial_result},
	},
	prelude::*,
};
use api::{API_URL, CARD_FIELDS, SearchParams, USER_AGENT, get, lookup_url, parse, request};
use core::cell::RefCell;
use helpers::{NOVEL_PREFIX, arrange_chapters, is_novel, manga_id, page_url, parse_link};
use models::{
	ChaptersResponse, MangaPage, NovelResponse, PageResponse, ReadResponse, SearchResponse,
};

// Page lists count toward the site's chapter limit; its app reuses one for 5 minutes.
const PAGE_CACHE_SECONDS: i64 = 5 * 60;

struct Atsumaru {
	seed: u32,
	// Chapter url to fetch time and image paths
	pages: RefCell<BTreeMap<String, (i64, Vec<String>)>>,
}

impl Source for Atsumaru {
	fn new() -> Self {
		set_rate_limit(10, 1, TimeUnit::Seconds);
		Self {
			seed: current_date().rem_euclid(2_147_483_646) as u32 + 1,
			pages: RefCell::new(BTreeMap::new()),
		}
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		if let Some((key, _)) = query.as_deref().map(str::trim).and_then(parse_link) {
			let found: SearchResponse = get(&lookup_url(&[manga_id(&key)], CARD_FIELDS))?;
			if !found.hits.is_empty() {
				return Ok(found.into_page(settings::label_novels()));
			}
		}

		let mut search = SearchParams::new(query);
		search.seed = self.seed;
		let mut tapped = Vec::new();
		for filter in filters {
			match filter {
				FilterValue::Sort {
					index, ascending, ..
				} => {
					search.sort = index as usize;
					search.ascending = ascending;
				}
				FilterValue::MultiSelect {
					id,
					included,
					excluded,
				} => match id.as_str() {
					"genre" => {
						search.genres = included;
						search.excluded_genres.extend(excluded);
					}
					"demographic" => {
						search.demographics = included;
						search.excluded_tags.extend(excluded);
					}
					"type" => search.types = included,
					"rating" => {
						search.ratings = included;
						search.adult_only = false;
					}
					"status" => search.statuses = included,
					_ => {}
				},
				FilterValue::Select { id, value } => match id.as_str() {
					"genre_match" => search.any_genre = value == "any",
					"genre" => tapped.push(value),
					_ => {}
				},
				FilterValue::Text { id, value } if id == "author" => search.author = Some(value),
				FilterValue::Range { id, from, to } => match id.as_str() {
					"year" => search.years = (from, to),
					"chapters" => search.chapters = (from, to),
					_ => {}
				},
				FilterValue::Check { id, value } if id == "official" => {
					search.official = value == 1
				}
				_ => {}
			}
		}

		if !tapped.is_empty() {
			let (genres, tags) = filters::tag_ids(&tapped)?;
			search.genres.extend(genres);
			search.tags.extend(tags);
		}

		// Explicit search filters override hidden genres and tags.
		let genres = &search.genres;
		search.excluded_genres.retain(|id| !genres.contains(id));
		let (tags, demographics) = (&search.tags, &search.demographics);
		search
			.excluded_tags
			.retain(|id| !tags.contains(id) && !demographics.contains(id));

		search.page(page, settings::label_novels())
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let id = manga_id(&manga.key);
		let page_request = request(&format!("{API_URL}/manga/page?id={id}"))?;
		// Series responses omit content ratings.
		let (page, rating) = if needs_details {
			let rating_request =
				request(&lookup_url(&[id], "id,isAdult,mbContentRating,genreIds"))?;
			let mut responses = Request::send_all([page_request, rating_request]).into_iter();
			let (Some(page), Some(rating)) = (responses.next(), responses.next()) else {
				bail!("Atsumaru didn't answer");
			};
			let rating = rating
				.ok()
				.and_then(|response| parse::<SearchResponse>(response).ok())
				.and_then(|search| search.hits.into_iter().next())
				.map(|hit| hit.document);
			(page?, rating)
		} else {
			(page_request.send()?, None)
		};
		let Some(MangaPage {
			info,
			chapters,
			scanlators,
			has_more_chapters,
		}) = parse::<PageResponse>(page)?.manga_page
		else {
			bail!("This series is no longer on Atsumaru");
		};
		let novel = is_novel(info.medium.as_deref());

		if needs_details {
			manga.copy_from(info.into_manga(settings::label_novels(), rating));
			if needs_chapters && has_more_chapters {
				send_partial_result(&manga);
			}
		}

		if needs_chapters {
			let id = manga_id(&manga.key);
			// Series responses cap chapter lists.
			let chapters = if has_more_chapters {
				let url = format!("{API_URL}/manga/allChapters?mangaId={id}");
				get::<ChaptersResponse>(&url)?.chapters
			} else {
				chapters
			};
			let excluded = settings::excluded_scanlators();
			let preferred = settings::preferred_scanlators();
			let chapters = arrange_chapters(
				chapters,
				&scanlators,
				&excluded,
				&preferred,
				settings::deduplicate(),
			)
			.into_iter()
			.map(|chapter| chapter.into_chapter(id, novel, &scanlators))
			.collect();
			manga.chapters = Some(chapters);
		}

		Ok(manga)
	}

	fn get_page_list(&self, manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let novel = manga.key.starts_with(NOVEL_PREFIX);
		let id = manga_id(&manga.key);
		let kind = if novel { "novelChapter" } else { "chapter" };
		let url = format!(
			"{API_URL}/read/{kind}?mangaId={}&chapterId={}",
			id, chapter.key
		);

		if novel {
			let paragraphs = get::<NovelResponse>(&url)?.read_novel_chapter.paragraphs;
			let text = paragraphs
				.iter()
				.map(|paragraph| paragraph.trim())
				.filter(|paragraph| !paragraph.is_empty())
				.map(|paragraph| paragraph.escape_markdown())
				.collect::<Vec<_>>()
				.join("\n\n");
			if text.is_empty() {
				bail!("This chapter has no text");
			}
			return Ok(vec![Page {
				content: PageContent::text(text),
				..Default::default()
			}]);
		}

		let now = current_date();
		let fresh =
			|(fetched, _): &(i64, Vec<String>)| (0..PAGE_CACHE_SECONDS).contains(&(now - fetched));
		let cached = self
			.pages
			.borrow()
			.get(&url)
			.filter(|entry| fresh(entry))
			.map(|(_, images)| images.clone());
		let images = match cached {
			Some(images) => images,
			None => {
				let mut read = get::<ReadResponse>(&url)?.read_chapter;
				if read.is_promo() {
					Request::head(format!("{API_URL}/android/download"))?
						.header("Cache-Control", "no-cache")
						.header("User-Agent", USER_AGENT)
						.send()?;
					read = get::<ReadResponse>(&url)?.read_chapter;
					if read.is_promo() {
						bail!("Chapter limit reached, try again later");
					}
				}
				let images = read
					.pages
					.into_iter()
					.map(|page| page.image)
					.collect::<Vec<_>>();
				if images.is_empty() {
					bail!("This chapter has no pages");
				}
				let mut cache = self.pages.borrow_mut();
				cache.retain(|_, entry| fresh(entry));
				cache.insert(url, (now, images.clone()));
				images
			}
		};
		Ok(images
			.iter()
			.map(|image| Page {
				content: PageContent::url(page_url(image)),
				..Default::default()
			})
			.collect())
	}
}

impl ListingProvider for Atsumaru {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		home::listing_page(&listing.id, page)
	}
}

impl DeepLinkHandler for Atsumaru {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		Ok(parse_link(&url).map(|(manga_key, chapter)| match chapter {
			Some(key) => DeepLinkResult::Chapter { manga_key, key },
			None => DeepLinkResult::Manga { key: manga_key },
		}))
	}
}

register_source!(
	Atsumaru,
	Home,
	ListingProvider,
	DynamicSettings,
	DeepLinkHandler
);
