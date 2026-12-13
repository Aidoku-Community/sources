#![no_std]
use aidoku::{
	BaseUrlProvider, Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, HashMap, Home,
	HomeComponent, HomeLayout, HomePartialResult, Link, LinkValue, Listing, ListingProvider, Manga,
	MangaPageResult, MangaWithChapter, NotificationHandler, Page, PageContent, Result, Source,
	WebLoginHandler,
	alloc::{String, Vec, string::ToString, vec},
	helpers::uri::{QueryParameters, encode_uri_component},
	imports::{
		net::{Request, RequestError, Response},
		std::{current_date, send_partial_result},
	},
	prelude::*,
};
use core::cell::RefCell;

mod helpers;
mod models;
mod settings;
mod web;

use models::*;
use settings::VERIFY_KEY;
use web::*;

const CONTENT_TYPES: &[&str] = &["manga", "manhwa", "manhua", "other"];
// adult, boys love, ecchi, girls love, hentai, smut
const NSFW_GENRE_IDS: &[&str] = &["87264", "8", "87265", "13", "87266", "87268"];

// other versions tried when a chapter version fails to load
const MAX_CHAPTER_FALLBACKS: usize = 3;

/// Number of a chapter version. Looked up by its key in the chapter list when the app
/// only passes the manga and chapter keys.
fn chapter_number(
	web_view: &mut ComixWebView,
	api_url: &str,
	manga_key: &str,
	chapter: &Chapter,
) -> Result<Option<f32>> {
	if chapter.chapter_number.is_some() {
		return Ok(chapter.chapter_number);
	}
	let mut page = 1;
	loop {
		let url = format!(
			"{api_url}/manga/{manga_key}/chapters?limit=100&page={page}&order[number]=desc"
		);
		let response = web_view.build_request(&url)?.send()?;
		let result = web_view
			.decode_json_owned::<ChapterDetailsResponse>(&response)?
			.result;
		if let Some(found) = result
			.items
			.iter()
			.find(|c| c.id.to_string() == chapter.key)
		{
			return Ok(Some(found.number));
		}
		if result.meta.page >= result.meta.last_page {
			return Ok(None);
		}
		page += 1;
	}
}

/// Pages of one chapter version; `None` when this version is broken.
fn fetch_pages(web_view: &mut ComixWebView, api_url: &str, id: &str) -> Result<Option<Vec<Page>>> {
	let response = web_view
		.build_request(&format!("{api_url}/chapters/{id}"))?
		.send()?;
	// only a missing or empty chapter counts as broken; challenges, rate limits and
	// decoding errors hit every version alike, so report them instead
	if response.status_code() == 404 {
		return Ok(None);
	}
	let Some(result) = web_view
		.decode_json_owned::<ChapterResponse>(&response)?
		.result
	else {
		return Ok(None);
	};

	let base_url = result.pages.base_url.trim_end_matches('/');
	let pages: Vec<Page> = result
		.pages
		.items
		.into_iter()
		.map(|page| {
			let url = if page.url.starts_with("http") {
				page.url
			} else {
				format!("{base_url}/{}", page.url.trim_start_matches('/'))
			};
			Page {
				content: PageContent::url(url),
				..Default::default()
			}
		})
		.collect();
	Ok((!pages.is_empty()).then_some(pages))
}

struct Comix {
	web_view: RefCell<ComixWebView>,
}

impl Source for Comix {
	fn new() -> Self {
		Self {
			web_view: RefCell::new(ComixWebView::new()),
		}
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		let mut web_view = self.web_view.borrow_mut();
		let api_url = settings::api_url();

		let mut qs = QueryParameters::new();
		qs.push("page", Some(&page.to_string()));
		if query.is_some() {
			qs.push("keyword", query.as_deref());
		}

		let mut hidden_types = {
			let types = settings::hidden_types();
			if types.is_empty() { None } else { Some(types) }
		};
		let mut hidden_terms = settings::hidden_terms();

		let mut has_sort_filter = false;

		for filter in filters {
			match filter {
				FilterValue::Text { id, value } => {
					let url = format!(
						"{api_url}/tags/search?type={id}&q={}",
						encode_uri_component(&value)
					);
					let response = web_view.build_request(&url)?.send()?;
					let tags = web_view
						.decode_json_owned::<TagSearchResponse>(&response)?
						.result;
					// prefer an exact name match over the first fuzzy result
					let tag_id = tags
						.iter()
						.find(|t| t.label.eq_ignore_ascii_case(value.trim()))
						.or(tags.first())
						.map(|t| t.id)
						.ok_or_else(|| error!("No matching {id}s"))?;
					qs.push(&format!("{id}s[]"), Some(&tag_id.to_string()));
				}
				FilterValue::Sort {
					id,
					index,
					ascending,
				} => {
					qs.push(
						&format!(
							"{id}[{}]",
							match index {
								0 => "relevance",
								1 => "chapter_updated_at",
								2 => "created_at",
								3 => "title",
								4 => "year",
								5 => "score",
								6 => "views_7d",
								7 => "views_30d",
								8 => "views_90d",
								9 => "views_total",
								10 => "follows_total",
								_ => "relevance",
							}
						),
						Some(if (index == 3 && !ascending) || (index != 3 && ascending) {
							"asc"
						} else {
							"desc"
						}),
					);
					has_sort_filter = true;
				}
				FilterValue::Select { id, value } => {
					qs.push(&id, Some(&value));
				}
				FilterValue::MultiSelect {
					id,
					included,
					excluded,
				} => {
					// if any content type is set manually, skip our content type filters
					if id == "types[]" {
						hidden_types = None;
					}
					for value in included {
						// if a hidden term is manually included in filters, skip hiding it
						if id == "genres[]" {
							let id_num = value.parse::<i32>().unwrap_or_default();
							if let Some(pos) = hidden_terms.iter().position(|&x| x == id_num) {
								hidden_terms.swap_remove(pos);
								continue;
							}
							qs.push("genres_in[]", Some(&value));
						} else {
							qs.push(&id, Some(&value));
						}
					}
					for value in excluded {
						// make sure hidden terms aren't added to query params twice
						if id == "genres[]" {
							if hidden_terms.contains(&value.parse().unwrap_or_default()) {
								continue;
							}

							qs.push("genres_ex[]", Some(&value));
						} else {
							qs.push(&id, Some(&format!("-{value}")));
						}
					}
				}
				_ => continue,
			}
		}

		if !has_sort_filter {
			qs.push("order[relevance]", Some("desc"));
		}

		if let Some(hidden_types) = hidden_types {
			for &typ in CONTENT_TYPES {
				if !hidden_types.iter().any(|s| s.as_str() == typ) {
					qs.push("types[]", Some(typ));
				}
			}
		}

		for term in hidden_terms {
			qs.push("genres_ex[]", Some(&term.to_string()));
		}

		if settings::hide_nsfw() {
			for genre_id in NSFW_GENRE_IDS {
				qs.push("genres_ex[]", Some(genre_id));
			}
		}

		let url = format!("{api_url}/manga?{qs}");
		let response = web_view.build_request(&url)?.send()?;
		web_view
			.decode_json_owned::<SearchResponse>(&response)
			.map(Into::into)
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let mut web_view = self.web_view.borrow_mut();
		let api_url = settings::api_url();

		if needs_details {
			let url = format!(
				"{api_url}/manga/{}?includes[]=demographic\
									&includes[]=genre\
									&includes[]=theme\
									&includes[]=author\
									&includes[]=artist\
									&includes[]=publisher",
				manga.key
			);
			let response = web_view.build_request(&url)?.send()?;
			let json: SingleMangaResponse = web_view.decode_json_owned(&response)?;

			manga.copy_from(json.result.into_detailed_manga());

			if needs_chapters {
				send_partial_result(&manga);
			}
		}

		if needs_chapters {
			let limit = 100;
			let mut page = 1;
			let deduplicate = settings::dedupchapter();
			let mut chapter_map: HashMap<String, ComixChapter> = HashMap::new();
			let mut chapter_list: Vec<ComixChapter> = Vec::new();

			loop {
				let mut params = QueryParameters::new();
				params.push("limit", Some(limit.to_string().as_str()));
				params.push("page", Some(page.to_string().as_str()));
				params.push("order[number]", Some("desc"));

				let url = format!("{api_url}/manga/{}/chapters?{params}", manga.key);
				let response = web_view.build_request(&url)?.send()?;
				let res = web_view.decode_json_owned::<ChapterDetailsResponse>(&response)?;

				let items = res.result.items;

				if deduplicate {
					for item in items {
						helpers::dedup_insert(&mut chapter_map, item);
					}
				} else {
					chapter_list.extend(items);
				}

				if res.result.meta.page >= res.result.meta.last_page {
					break;
				}

				page += 1;
			}

			let mut chapters: Vec<Chapter> = if deduplicate {
				chapter_map.into_values().map(Into::into).collect()
			} else {
				chapter_list.into_iter().map(Into::into).collect()
			};

			if deduplicate {
				chapters.sort_by(|a, b| {
					b.chapter_number
						.partial_cmp(&a.chapter_number)
						.unwrap_or(core::cmp::Ordering::Equal)
				});
			}

			manga.chapters = Some(chapters);
		}

		Ok(manga)
	}

	fn get_page_list(&self, manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let mut web_view = self.web_view.borrow_mut();
		let api_url = settings::api_url();
		if let Some(pages) = fetch_pages(&mut web_view, &api_url, &chapter.key)? {
			return Ok(pages);
		}

		// this version is broken: try the other groups' versions of the same chapter,
		// starting with the group that worked last time for this manga
		let preferred = settings::preferred_group(&manga.key);
		let Some(number) = chapter_number(&mut web_view, &api_url, &manga.key, &chapter)? else {
			bail!("Failed to load chapter")
		};
		let url = format!(
			"{api_url}/manga/{}/chapters?number={number}&limit=100&page=1",
			manga.key
		);
		let response = web_view.build_request(&url)?.send()?;
		let mut versions = web_view
			.decode_json_owned::<ChapterDetailsResponse>(&response)?
			.result
			.items;
		versions.retain(|v| v.number == number && v.id.to_string() != chapter.key);
		let is_preferred = |v: &ComixChapter| {
			preferred.is_some() && helpers::group_label(v) == preferred.as_deref()
		};
		versions.sort_by(|a, b| {
			is_preferred(b).cmp(&is_preferred(a)).then_with(|| {
				if helpers::is_better(a, b) {
					core::cmp::Ordering::Less
				} else if helpers::is_better(b, a) {
					core::cmp::Ordering::Greater
				} else {
					core::cmp::Ordering::Equal
				}
			})
		});

		for version in versions.iter().take(MAX_CHAPTER_FALLBACKS) {
			if let Some(pages) = fetch_pages(&mut web_view, &api_url, &version.id.to_string())? {
				if let Some(group) = helpers::group_label(version) {
					settings::set_preferred_group(&manga.key, group);
				}
				return Ok(pages);
			}
		}
		bail!("No working version of chapter {number} found")
	}
}

impl Home for Comix {
	fn get_home(&self) -> Result<HomeLayout> {
		// send basic layout
		send_partial_result(&HomePartialResult::Layout(HomeLayout {
			components: vec![
				HomeComponent {
					title: Some("Most Recent Popular".into()),
					subtitle: None,
					value: aidoku::HomeComponentValue::empty_scroller(),
				},
				HomeComponent {
					title: Some("Most Follows New Comics".into()),
					subtitle: None,
					value: aidoku::HomeComponentValue::empty_scroller(),
				},
				HomeComponent {
					title: Some("Latest Updates (Hot)".into()),
					subtitle: None,
					value: aidoku::HomeComponentValue::empty_scroller(),
				},
				HomeComponent {
					title: Some("Recently Added".into()),
					subtitle: None,
					value: aidoku::HomeComponentValue::empty_manga_chapter_list(),
				},
			],
		}));

		let extra_qs = if settings::hide_nsfw() {
			NSFW_GENRE_IDS
				.iter()
				.map(|id| format!("&genres_ex[]={id}"))
				.collect::<String>()
		} else {
			Default::default()
		};

		let hidden_types = settings::hidden_types();
		let hidden_terms = settings::hidden_terms();

		let mut web_view = self.web_view.borrow_mut();
		let api_url = settings::api_url();

		let responses: [core::result::Result<Response, RequestError>; 4] = Request::send_all([
			// most recent popular
			web_view.build_request(&format!(
				"{api_url}/manga/top?type=trending&days=1&limit=20{extra_qs}"
			))?,
			// most follows new comics
			web_view.build_request(&format!(
				"{api_url}/manga/top?type=follows&days=1&limit=20{extra_qs}"
			))?,
			// latest updates (hot)
			web_view.build_request(&format!(
				"{api_url}/manga?scope=hot&limit=30&order[chapter_updated_at]=desc&page=1{extra_qs}"
			))?,
			// recently added
			web_view.build_request(&format!(
				"{api_url}/manga?order[created_at]=desc&limit=10&page=1{extra_qs}"
			))?,
		])
		.try_into()
		.expect("requests vec length should be 4");

		let [popular_res, follows_res, latest_res, recent_res] = responses;

		for (response, title) in [
			(popular_res, "Most Recent Popular"),
			(follows_res, "Most Follows New Comics"),
			(latest_res, "Latest Updates (Hot)"),
		] {
			let entries = web_view
				.decode_json_owned::<SearchResponse>(&response?)?
				.result
				.items
				.into_iter()
				.filter(|m| !m.is_hidden(&hidden_types, &hidden_terms))
				.map(|m| {
					let manga = Manga::from(m);
					Link {
						title: manga.title.clone(),
						subtitle: None,
						image_url: manga.cover.clone(),
						value: Some(LinkValue::Manga(manga)),
					}
				})
				.collect();
			send_partial_result(&HomePartialResult::Component(HomeComponent {
				title: Some(title.into()),
				subtitle: None,
				value: aidoku::HomeComponentValue::Scroller {
					entries,
					listing: Some(Listing {
						id: title.into(),
						name: title.into(),
						..Default::default()
					}),
				},
			}));
		}

		{
			let entries = web_view
				.decode_json_owned::<SearchResponse>(&recent_res?)?
				.result
				.items
				.into_iter()
				.filter(|m| !m.is_hidden(&hidden_types, &hidden_terms))
				.map(|m| {
					let chapter_number = m.latest_chapter;
					let manga = Manga::from(m);
					MangaWithChapter {
						manga,
						chapter: Chapter {
							chapter_number,
							..Default::default()
						},
					}
				})
				.collect();
			let title = "Recently Added";
			send_partial_result(&HomePartialResult::Component(HomeComponent {
				title: Some(title.into()),
				subtitle: None,
				value: aidoku::HomeComponentValue::MangaChapterList {
					page_size: None,
					entries,
					listing: Some(Listing {
						id: title.into(),
						name: title.into(),
						..Default::default()
					}),
				},
			}));
		}

		Ok(HomeLayout::default())
	}
}

impl ListingProvider for Comix {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		let trending = |types: Vec<String>| {
			self.get_search_manga_list(
				None,
				page,
				vec![
					FilterValue::Sort {
						id: "order".into(),
						index: 8, // most views 1mo
						ascending: false,
					},
					FilterValue::MultiSelect {
						id: "types[]".into(),
						included: types,
						excluded: Default::default(),
					},
				],
			)
		};

		fn get_listing_page(comix: &Comix, url: &str) -> Result<MangaPageResult> {
			let extra_qs = if settings::hide_nsfw() {
				NSFW_GENRE_IDS
					.iter()
					.map(|id| format!("&genres_ex[]={id}"))
					.collect::<String>()
			} else {
				Default::default()
			};
			let hidden_types = settings::hidden_types();
			let hidden_terms = settings::hidden_terms();
			let url = format!("{url}{extra_qs}");
			let mut web_view = comix.web_view.borrow_mut();

			let response = web_view.build_request(&url)?.send()?;
			web_view
				.decode_json_owned::<SearchResponse>(&response)
				.map(|r| r.result.into_filtered(&hidden_types, &hidden_terms))
		}

		let api_url = settings::api_url();
		match listing.id.as_str() {
			"Trending Webtoon" => trending(vec!["manhua".into(), "manhwa".into()]),
			"Trending Manga" => trending(vec!["manga".into()]),

			"Most Recent Popular" => get_listing_page(
				self,
				&format!("{api_url}/manga/top?type=trending&days=1&limit=50"),
			),
			"Most Follows New Comics" => get_listing_page(
				self,
				&format!("{api_url}/manga/top?type=follows&days=1&limit=50"),
			),

			"Latest Updates (Hot)" => get_listing_page(
				self,
				&format!(
					"{api_url}/manga?scope=hot&limit=30&order[chapter_updated_at]=desc&page={page}"
				),
			),
			"Recently Added" => get_listing_page(
				self,
				&format!("{api_url}/manga?order[created_at]=desc&limit=30&page={page}"),
			),

			_ => bail!("Unknown listing"),
		}
	}
}

impl NotificationHandler for Comix {
	fn handle_notification(&self, notification: String) {
		if notification == "resetFilters" {
			settings::reset_filters();
		}
	}
}

impl DeepLinkHandler for Comix {
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		let Some((_, path)) = url
			.strip_prefix("https://")
			.and_then(|url| url.split_once('/'))
		else {
			return Ok(None);
		};

		// ex: https://comix.to/title/pvry-one-piece
		// ex: https://comix.to/title/pvry-one-piece/5498414-chapter-1

		let mut segments = path.split('/');

		if let (Some("title"), Some(manga_segment)) = (segments.next(), segments.next()) {
			// ex: pvry-one-piece -> pvry
			let manga_key = manga_segment.split('-').next().unwrap_or(manga_segment);

			if let Some(chapter_segment) = segments.next() {
				// ex: 5498414-chapter-1 -> 5498414
				let chapter_key = chapter_segment.split('-').next().unwrap_or("");
				return Ok(Some(DeepLinkResult::Chapter {
					manga_key: manga_key.to_string(),
					key: chapter_key.to_string(),
				}));
			} else {
				return Ok(Some(DeepLinkResult::Manga {
					key: manga_key.to_string(),
				}));
			}
		}

		Ok(None)
	}
}

const VERIFY_COOKIE_KEY: &str = "waf_pass";

impl WebLoginHandler for Comix {
	fn handle_web_login(&self, key: String, cookies: HashMap<String, String>) -> Result<bool> {
		if key == VERIFY_KEY {
			// This is verifying button not to be confused with actual login button.
			// We need to intercept waf_pass cookie so that we can pass the checks.
			// This will not log you in even if you do the login page afterward.
			return Ok(cookies.get(VERIFY_COOKIE_KEY).is_some_and(|pass| {
				let Some((timestamp, _)) = pass.split_once('.') else {
					return false;
				};
				let current_timestamp = current_date();
				current_timestamp - timestamp.parse::<i64>().unwrap_or(0) < 30 * 60
			}));
		}

		Ok(false)
	}
}

impl BaseUrlProvider for Comix {
	fn get_base_url(&self) -> Result<String> {
		Ok(settings::base_url())
	}
}

register_source!(
	Comix,
	Home,
	ListingProvider,
	NotificationHandler,
	DeepLinkHandler,
	WebLoginHandler,
	BaseUrlProvider
);
