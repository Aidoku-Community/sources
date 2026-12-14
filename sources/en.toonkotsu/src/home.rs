use crate::{
	Toonkotsu,
	api::{BASE_URL, BrowseParams, json_request, parse},
	models::{Card, CardList, LatestList, Shown},
	settings,
};
use aidoku::{
	Chapter, Home, HomeComponent, HomeComponentValue, HomeLayout, HomePartialResult, Link, Listing,
	ListingKind, Manga, MangaPageResult, MangaWithChapter, Result,
	alloc::{String, Vec, format, string::ToString, vec},
	imports::{
		net::{Request, Response},
		std::{current_date, send_partial_result},
	},
	prelude::*,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Layout {
	Featured,
	Ranked(i32),
	Chapters,
	Row,
}

pub const SECTIONS: [(&str, Layout); 15] = [
	("popular", Layout::Featured),
	("rated", Layout::Ranked(3)),
	("genre", Layout::Row),
	("publisher", Layout::Row),
	("best", Layout::Row),
	("latest", Layout::Chapters),
	("added", Layout::Row),
	("fresh", Layout::Row),
	("followed", Layout::Featured),
	("completed", Layout::Row),
	("short", Layout::Row),
	("binge", Layout::Featured),
	("views90", Layout::Ranked(4)),
	("week", Layout::Row),
	("gems", Layout::Row),
];

/// Rows that rotate pick from these, a day at a time.
pub const ROTATING_GENRES: [&str; 18] = [
	"Action",
	"Revenge",
	"Romance",
	"Fantasy",
	"Isekai",
	"Comedy",
	"Martial Arts",
	"Drama",
	"Mystery",
	"Horror",
	"Sci-Fi",
	"Slice Of Life",
	"Sports",
	"Thriller",
	"Reincarnation",
	"Psychological",
	"Villainess",
	"Historical",
];

pub const ROTATING_PUBLISHERS: [&str; 20] = [
	"Tapas",
	"INKR Comics",
	"Webtoon",
	"WebComics",
	"MANGA Plus",
	"Pocket Comics",
	"Manta",
	"Manga Planet",
	"Manga Up!",
	"Lezhin",
	"Comikey",
	"Kodansha Comics",
	"VIZ Media",
	"Toomics",
	"Seven Seas Entertainment",
	"Yen Press",
	"Tappytoon",
	"TOKYOPOP",
	"K MANGA",
	"J-Novel Club",
];

fn todays<'a>(choices: &[&'a str]) -> &'a str {
	choices[(current_date() / 86_400).rem_euclid(choices.len() as i64) as usize]
}

fn genre() -> String {
	settings::genre_spotlight().unwrap_or_else(|| todays(&ROTATING_GENRES).into())
}

fn publisher() -> String {
	settings::publisher_spotlight().unwrap_or_else(|| todays(&ROTATING_PUBLISHERS).into())
}

fn this_year() -> i64 {
	// An average Gregorian year in seconds; leap days shift the turn of the year by under a day.
	1970 + current_date().div_euclid(31_556_952)
}

fn year(choice: &str) -> String {
	match choice {
		"this" => this_year().to_string(),
		"last" => (this_year() - 1).to_string(),
		year => year.into(),
	}
}

pub fn title(id: &str) -> String {
	match id {
		"popular" => format!(
			"Most Popular {}",
			match settings::popular_period().as_str() {
				"day" => "Today",
				"month" => "This Month",
				"all" => "of All Time",
				_ => "This Week",
			}
		),
		"genre" => format!("Most Popular {}", genre()),
		"publisher" => format!("Most Popular on {}", publisher()),
		"best" => format!("The Best of {}", year(&settings::best_of_year())),
		"latest" => "Latest Titles".into(),
		"followed" => format!(
			"Most Read {}",
			match settings::most_read_period().as_str() {
				"this" => "This Year",
				"last" => "Last Year",
				_ => "of All Time",
			}
		),
		"fresh" => "New and Popular Right Now".into(),
		"added" => "Recently Added".into(),
		"rated" => "Top Rated of All Time".into(),
		"completed" => "Finished and Loved".into(),
		"short" => "Short Reads".into(),
		"binge" => "Long and Finished".into(),
		"views90" => "Most Viewed in 90 Days".into(),
		"week" => "Updated This Week".into(),
		_ => "Little Known, Well Rated".into(),
	}
}

/// Where a row's titles come from. Only browse filters by the settings; the rest are
/// filtered here.
#[derive(Clone, Copy)]
enum Feed {
	Paged { page: i32 },
	Cards,
	Latest,
}

fn feed(id: &str, page: i32) -> Result<Option<(Feed, Request)>> {
	let mut params = BrowseParams::sorted(page, "follows");
	if params.matches_nothing() || (page > 1 && matches!(id, "popular" | "views90")) {
		return Ok(None);
	}
	let api = |feed: Feed, path: String| -> Result<Option<(Feed, Request)>> {
		Ok(Some((feed, json_request(format!("{BASE_URL}{path}"))?)))
	};
	// The site counts pages from 0.
	let top = |kind: &str| {
		api(
			Feed::Paged { page },
			format!("/api/top?kind={kind}&origin=all&page={}", page - 1),
		)
	};
	match id {
		"popular" => {
			return api(
				Feed::Cards,
				format!("/api/home/popular?period={}", settings::popular_period()),
			);
		}
		"rated" => return top("rated"),
		"added" => return top("new"),
		"followed" => match settings::most_read_period().as_str() {
			"all" => return top("followed"),
			period => params.year = Some(year(period)),
		},
		"latest" => return api(Feed::Latest, format!("/api/latest?page={}", page - 1)),
		"views90" => return api(Feed::Cards, "/api/most-viewed?days=90".into()),
		"fresh" => params.added = Some("30".into()),
		"genre" => params.tags = vec![genre()],
		"publisher" => params.publisher = Some(publisher()),
		"best" => {
			params.sort = Some("rating".into());
			params.year = Some(year(&settings::best_of_year()));
		}
		"completed" => {
			params.sort = Some("rating".into());
			params.statuses = vec!["completed".into()];
		}
		"short" => {
			params.sort = Some("rating".into());
			params.statuses = vec!["completed".into()];
			params.chapters = (None, Some(30));
		}
		"binge" => {
			params.sort = None;
			params.statuses = vec!["completed".into()];
			params.chapters = (Some(100), None);
		}
		"week" => {
			params.sort = Some("updated".into());
			params.updated = Some("7".into());
		}
		"gems" => {
			params.score = Some("8".into());
			params.ascending = true;
		}
		_ => bail!("Unknown listing"),
	}
	Ok(Some((Feed::Paged { page }, json_request(params.url())?)))
}

fn cards(feed: Feed, response: Response) -> Result<(Vec<Card>, bool)> {
	Ok(match feed {
		Feed::Paged { page } => {
			let list: CardList = parse(response)?;
			let has_next_page = list.pages.is_some_and(|pages| page < pages);
			(list.items, has_next_page)
		}
		Feed::Cards => (parse::<CardList>(response)?.items, false),
		Feed::Latest => {
			let items: Vec<Card> = parse::<LatestList>(response)?
				.items
				.into_iter()
				.map(|item| item.manga)
				.collect();
			let has_next_page = !items.is_empty();
			(items, has_next_page)
		}
	})
}

pub fn listing_page(id: &str, page: i32) -> Result<MangaPageResult> {
	let Some((feed, request)) = feed(id, page)? else {
		return Ok(MangaPageResult::default());
	};
	let (items, has_next_page) = cards(feed, request.send()?)?;
	let shown = Shown::new();
	Ok(MangaPageResult {
		entries: items
			.into_iter()
			.filter(|card| shown.allows(card))
			.map(Into::into)
			.collect(),
		has_next_page,
	})
}

fn fill(
	(id, layout): (&str, Layout),
	name: &str,
	feed: Feed,
	response: Response,
) -> Result<HomeComponentValue> {
	let shown = Shown::new();
	let listing = Some(Listing {
		id: id.into(),
		name: name.into(),
		kind: ListingKind::Default,
	});
	if layout == Layout::Chapters {
		let blocked = settings::blocked_groups();
		let entries = parse::<LatestList>(response)?
			.items
			.into_iter()
			.filter(|item| shown.allows(&item.manga))
			.filter_map(|item| {
				let chapter = Chapter::from(
					item.chapters
						.into_iter()
						.find(|entry| !entry.blocked_by(&blocked))?,
				);
				Some(MangaWithChapter {
					manga: item.manga.into(),
					chapter: Chapter {
						url: None,
						..chapter
					},
				})
			})
			.collect();
		return Ok(HomeComponentValue::MangaChapterList {
			page_size: Some(5),
			entries,
			listing,
		});
	}
	let items = cards(feed, response)?
		.0
		.into_iter()
		.filter(|card| shown.allows(card));
	if layout == Layout::Featured {
		return Ok(HomeComponentValue::BigScroller {
			entries: items
				.map(|card| card.into_full_manga(None, Vec::new()))
				.collect(),
			auto_scroll_interval: Some(8.0),
		});
	}
	let entries: Vec<Link> = items.map(|card| Manga::from(card).into()).collect();
	Ok(match layout {
		Layout::Ranked(page_size) => HomeComponentValue::MangaList {
			ranking: true,
			page_size: Some(page_size),
			entries,
			listing,
		},
		_ => HomeComponentValue::Scroller { entries, listing },
	})
}

impl Home for Toonkotsu {
	fn get_home(&self) -> Result<HomeLayout> {
		let shown = settings::home_sections();
		let mut sections = Vec::new();
		let mut requests = Vec::new();
		for section @ (id, _) in SECTIONS {
			if shown
				.as_ref()
				.is_some_and(|shown| !shown.iter().any(|value| value == id))
			{
				continue;
			}
			if let Some((feed, request)) = feed(id, 1)? {
				sections.push((section, title(id), feed));
				requests.push(request);
			}
		}

		send_partial_result(&HomePartialResult::Layout(HomeLayout {
			components: sections
				.iter()
				.map(|((_, layout), name, _)| HomeComponent {
					title: Some(name.clone()),
					subtitle: None,
					value: match layout {
						Layout::Featured => HomeComponentValue::empty_big_scroller(),
						Layout::Ranked(_) => HomeComponentValue::empty_manga_list(),
						Layout::Chapters => HomeComponentValue::empty_manga_chapter_list(),
						Layout::Row => HomeComponentValue::empty_scroller(),
					},
				})
				.collect(),
		}));

		let mut error = None;
		let components = sections
			.into_iter()
			.zip(Request::send_all(requests))
			.filter_map(|((section, name, feed), response)| {
				match response
					.map_err(Into::into)
					.and_then(|response| fill(section, &name, feed, response))
				{
					Ok(value) => Some(HomeComponent {
						title: Some(name),
						subtitle: None,
						value,
					}),
					Err(err) => {
						error = Some(err);
						None
					}
				}
			})
			.collect::<Vec<_>>();
		match error {
			Some(error) if components.is_empty() => Err(error),
			_ => Ok(HomeLayout { components }),
		}
	}
}
