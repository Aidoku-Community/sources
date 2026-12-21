#![no_std]
use aidoku::{
	Chapter, DeepLinkHandler, DeepLinkResult, FilterValue, Home, HomeComponent, HomeComponentValue,
	HomeLayout, ImageRequestProvider, Link, Listing, ListingProvider, Manga, MangaPageResult, Page,
	PageContent, PageContext, Result, Source,
	alloc::{String, Vec, vec},
	helpers::uri::QueryParameters,
	imports::{
		net::{Request, TimeUnit, set_rate_limit},
		std::send_partial_result,
	},
	prelude::*,
};
use core::cell::RefCell;

mod helpers;
mod parser;
mod search;
mod settings;
use helpers::{
	COMPLETED_STATUS, DEFAULT_BASE_URL, chapter_key, chapter_url, detect_base_url, fetch_html,
	listing, manga_key, manga_url, request,
};
use parser::{
	last_page, parse_cards, parse_chapters, parse_hero, parse_manga_details, parse_manga_page,
	parse_page_urls, parse_reader_manga_key, parse_team,
};
use search::{SearchEntry, fetch_series_list, normalize};
use settings::base_url_override;

/// The `ordenar` values of `/series/`, in the order of the sort filter.
const SORTS: &[&str] = &[
	"name",
	"created_at",
	"last_chapter_date",
	"bookmark_count",
	"rating_count",
	"view_count",
];

/// Series cards of `/series/`.
const ARCHIVE_CARDS: &str = "section[aria-labelledby=archive-heading] > ul.grid a.card";
/// The new chapters of the home page; the first grid holds pinned series.
const LATEST_CARDS: &str =
	"section[aria-labelledby=new-chapters-heading] > ul.grid:last-of-type a.card";

const SEARCH_PAGE_SIZE: usize = 20;

/// Safari's user agent, for the image CDN.
const IMAGE_USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15";

/// Rows per page of the home page lists, small enough for small screens.
const HOME_PAGE_SIZE: i32 = 3;

struct IkigaiMangas {
	/// Domain found by `detect_base_url`, kept for the rest of the session.
	detected_base_url: RefCell<Option<String>>,
	/// Every series, for searching by title. Loaded on the first search.
	series: RefCell<Option<Vec<SearchEntry>>>,
}

/// Query parameters of `/series/`.
struct SeriesQuery<'a> {
	sort: &'a str,
	ascending: bool,
	kind: Option<&'a str>,
	statuses: Vec<&'a str>,
	genres: Vec<&'a str>,
}

impl<'a> SeriesQuery<'a> {
	fn sorted(sort: &'a str) -> Self {
		Self {
			sort,
			ascending: false,
			kind: None,
			statuses: Vec::new(),
			genres: Vec::new(),
		}
	}

	fn url(&self, base_url: &str, page: i32) -> String {
		let mut params = QueryParameters::new();
		// Without a type the site also lists novels.
		match self.kind {
			Some(kind) => params.push("tipos[]", Some(kind)),
			None => {
				params.push("tipos[]", Some("comic"));
				params.push("tipos[]", Some("manga"));
			}
		}
		for status in &self.statuses {
			params.push("estados[]", Some(status));
		}
		for genre in &self.genres {
			params.push("generos[]", Some(genre));
		}
		params.push("ordenar", Some(self.sort));
		params.push(
			"direccion",
			Some(if self.ascending { "asc" } else { "desc" }),
		);
		params.push("pagina", Some(&format!("{page}")));
		format!("{base_url}/series/?{params}")
	}
}

impl Source for IkigaiMangas {
	fn new() -> Self {
		set_rate_limit(2, 1, TimeUnit::Seconds);
		Self {
			detected_base_url: RefCell::new(None),
			series: RefCell::new(None),
		}
	}

	fn get_search_manga_list(
		&self,
		query: Option<String>,
		page: i32,
		filters: Vec<FilterValue>,
	) -> Result<MangaPageResult> {
		// Filters are hidden while searching (`hidesFiltersWhileSearching`), since
		// the site has no title search: it's done on the list of every series.
		if let Some(query) = query.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
			return self.search_by_title(query, page);
		}

		let mut query = SeriesQuery::sorted("last_chapter_date");
		for filter in &filters {
			match filter {
				FilterValue::Sort {
					index, ascending, ..
				} => {
					if let Some(sort) = SORTS.get(*index as usize) {
						query.sort = sort;
						query.ascending = *ascending;
					}
				}
				FilterValue::Select { id, value } if id == "tipos[]" => {
					query.kind = Some(value);
				}
				FilterValue::MultiSelect { id, included, .. } => match id.as_str() {
					"estados[]" => query.statuses.extend(included.iter().map(String::as_str)),
					"generos[]" => query.genres.extend(included.iter().map(String::as_str)),
					_ => {}
				},
				_ => {}
			}
		}

		let base_url = self.base_url();
		let html = fetch_html(&query.url(&base_url, page))?;
		Ok(parse_manga_page(&html, &base_url, ARCHIVE_CARDS))
	}

	fn get_manga_update(
		&self,
		mut manga: Manga,
		needs_details: bool,
		needs_chapters: bool,
	) -> Result<Manga> {
		let base_url = self.base_url();
		let url = manga_url(&base_url, &manga.key);
		let html = fetch_html(&url)?;

		if needs_details {
			parse_manga_details(&html, &base_url, &mut manga);
			if needs_chapters {
				send_partial_result(&manga);
			}
		}

		if needs_chapters {
			// The series page has the first page of chapters; fetch the rest at once.
			let team = parse_team(&html);
			let mut chapters = parse_chapters(&html, &base_url, team.as_deref());
			let requests = (2..=last_page(&html))
				.map(|page| request(&format!("{url}?pagina={page}")))
				.collect::<Result<Vec<_>>>()?;
			for response in Request::send_all(requests) {
				let html = response?.get_html()?;
				chapters.extend(parse_chapters(&html, &base_url, team.as_deref()));
			}
			manga.chapters = Some(chapters);
		}

		Ok(manga)
	}

	fn get_page_list(&self, _manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
		let html = fetch_html(&chapter_url(&self.base_url(), &chapter.key))?;
		let urls = parse_page_urls(&html);
		if urls.is_empty() {
			bail!("No se encontraron las páginas del capítulo");
		}
		Ok(urls
			.into_iter()
			.map(|url| Page {
				content: PageContent::url(url),
				..Default::default()
			})
			.collect())
	}
}

impl IkigaiMangas {
	/// The url from settings if there is one, otherwise the detected domain.
	fn base_url(&self) -> String {
		if let Some(url) = base_url_override() {
			return url;
		}
		if let Some(url) = self.detected_base_url.borrow().as_ref() {
			return url.clone();
		}
		// Cache the fallback too, so a failed detection isn't retried on every request.
		let url = detect_base_url().unwrap_or_else(|| DEFAULT_BASE_URL.into());
		*self.detected_base_url.borrow_mut() = Some(url.clone());
		url
	}

	fn search_by_title(&self, query: &str, page: i32) -> Result<MangaPageResult> {
		let base_url = self.base_url();
		if self.series.borrow().is_none() {
			*self.series.borrow_mut() = Some(fetch_series_list(&base_url)?);
		}
		let series = self.series.borrow();
		let query = normalize(query);
		let mut results = series
			.iter()
			.flatten()
			.filter(|entry| entry.matches(&query))
			.skip((page as usize - 1) * SEARCH_PAGE_SIZE);
		let entries = results
			.by_ref()
			.take(SEARCH_PAGE_SIZE)
			.map(|entry| entry.to_manga(&base_url))
			.collect();
		Ok(MangaPageResult {
			entries,
			has_next_page: results.next().is_some(),
		})
	}
}

impl ListingProvider for IkigaiMangas {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		let base_url = self.base_url();
		let query = match listing.id.as_str() {
			// The top 100, on a single page.
			"Popular" => {
				let html = fetch_html(&format!("{base_url}/clasificacion/"))?;
				return Ok(MangaPageResult {
					entries: parse_cards(&html, &base_url, "div.grid > div.card"),
					has_next_page: false,
				});
			}
			"Latest" => {
				let html = fetch_html(&format!("{base_url}/?pagina={page}"))?;
				return Ok(parse_manga_page(&html, &base_url, LATEST_CARDS));
			}
			// The "Ver más" links of the home page.
			"Trending" => SeriesQuery::sorted("view_count"),
			"Newest" => SeriesQuery::sorted("created_at"),
			"Completed" => SeriesQuery {
				statuses: vec![COMPLETED_STATUS],
				..SeriesQuery::sorted("last_chapter_date")
			},
			_ => bail!("Listado no válido: {}", listing.id),
		};
		let html = fetch_html(&query.url(&base_url, page))?;
		Ok(parse_manga_page(&html, &base_url, ARCHIVE_CARDS))
	}
}

impl Home for IkigaiMangas {
	fn get_home(&self) -> Result<HomeLayout> {
		// Every section comes from the home page, in the same order.
		let base_url = self.base_url();
		let html = fetch_html(&base_url)?;
		let section = |id: &str| {
			let selector = format!("section[aria-labelledby={id}-heading] a[href^='/series/']");
			parse_cards(&html, &base_url, &selector)
				.into_iter()
				.map(Link::from)
				.collect::<Vec<_>>()
		};

		let components = vec![
			HomeComponent {
				title: None,
				subtitle: None,
				value: HomeComponentValue::BigScroller {
					entries: parse_hero(&html, &base_url),
					auto_scroll_interval: Some(8.0),
				},
			},
			HomeComponent {
				title: Some("Tendencias".into()),
				subtitle: None,
				value: HomeComponentValue::Scroller {
					entries: section("trends"),
					listing: Some(listing("Trending", "Tendencias")),
				},
			},
			HomeComponent {
				title: Some("Mejor Valoradas".into()),
				subtitle: None,
				value: HomeComponentValue::MangaList {
					ranking: true,
					page_size: Some(HOME_PAGE_SIZE),
					entries: section("top-rated"),
					listing: Some(listing("Popular", "Clasificación")),
				},
			},
			HomeComponent {
				title: Some("Últimos añadidos populares".into()),
				subtitle: None,
				value: HomeComponentValue::Scroller {
					entries: section("popular-news"),
					listing: Some(listing("Newest", "Últimos añadidos")),
				},
			},
			HomeComponent {
				title: Some("Completadas".into()),
				subtitle: None,
				value: HomeComponentValue::Scroller {
					entries: section("completed"),
					listing: Some(listing("Completed", "Completadas")),
				},
			},
			HomeComponent {
				title: Some("Nuevos Capítulos".into()),
				subtitle: None,
				value: HomeComponentValue::Scroller {
					entries: parse_cards(&html, &base_url, LATEST_CARDS)
						.into_iter()
						.map(Link::from)
						.collect(),
					listing: Some(listing("Latest", "Nuevos Capítulos")),
				},
			},
		];
		Ok(HomeLayout { components })
	}
}

impl ImageRequestProvider for IkigaiMangas {
	/// The image CDN refuses requests that don't look like a browser loading an
	/// image of the site, covers included. The app's default user agent lacks
	/// Safari's version, so send the headers Safari would.
	fn get_image_request(&self, url: String, _context: Option<PageContext>) -> Result<Request> {
		Ok(Request::get(url)?
			.header("User-Agent", IMAGE_USER_AGENT)
			.header("Referer", &format!("{}/", self.base_url()))
			.header(
				"Accept",
				"image/webp,image/avif,image/jxl,image/heic,image/heic-sequence,video/*;q=0.8,image/png,image/svg+xml,image/*;q=0.8,*/*;q=0.5",
			)
			.header("Sec-Fetch-Dest", "image")
			.header("Sec-Fetch-Mode", "no-cors")
			.header("Sec-Fetch-Site", "cross-site"))
	}
}

impl DeepLinkHandler for IkigaiMangas {
	/// Handles:
	///   /series/{slug}/  -> the series
	///   /capitulo/{id}/  -> the chapter
	fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
		if let Some(key) = manga_key(&url) {
			return Ok(Some(DeepLinkResult::Manga { key }));
		}

		let Some(key) = chapter_key(&url) else {
			return Ok(None);
		};
		// The chapter url doesn't include the series, so read it from the reader.
		let html = fetch_html(&chapter_url(&self.base_url(), &key))?;
		let manga_key =
			parse_reader_manga_key(&html).ok_or_else(|| error!("Serie no encontrada"))?;
		Ok(Some(DeepLinkResult::Chapter { manga_key, key }))
	}
}

register_source!(
	IkigaiMangas,
	ListingProvider,
	Home,
	ImageRequestProvider,
	DeepLinkHandler
);
