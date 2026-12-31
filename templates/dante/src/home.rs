use crate::{
	Params, Row,
	helpers::check_response,
	models::{Details, Entry, Pinned, Ratings, Sales, Stat},
	rsc, settings,
};
use aidoku::{
	AidokuError, HomeComponent, HomeComponentValue, HomeLayout, HomePartialResult, Link, Listing,
	MangaStatus, MangaWithChapter, Result,
	alloc::{String, Vec, vec},
	imports::{
		net::{Request, RequestError, Response},
		std::send_partial_result,
	},
	prelude::*,
};
use core::cmp::Reverse;

const ROW_SIZE: usize = 20;

#[derive(Default)]
pub struct Feeds {
	pub catalogue: Vec<Entry>,
	pub latest: Vec<Details>,
	pub pinned: Pinned,
	pub ratings: Ratings,
	pub popular: Vec<Stat>,
	pub sales: Sales,
}

fn listing(id: &str, name: &str) -> Option<Listing> {
	Some(Listing {
		id: id.into(),
		name: name.into(),
		..Default::default()
	})
}

fn updates(
	params: &Params,
	latest: &[Details],
	novels: bool,
	listing: Option<Listing>,
) -> HomeComponentValue {
	let hide_locked = settings::hide_locked();
	HomeComponentValue::MangaChapterList {
		page_size: Some(5),
		entries: latest
			.iter()
			.filter(|series| series.is_novel() == novels)
			.filter_map(|series| {
				let manga = series.card(params.base_url);
				let chapter = series
					.chapters
					.iter()
					.find(|chapter| !hide_locked || !chapter.is_locked)?
					.chapter(&manga.key);
				Some(MangaWithChapter { manga, chapter })
			})
			.collect(),
		listing,
	}
}

fn fill(params: &Params, title: &str, row: Row, feeds: &Feeds) -> HomeComponentValue {
	let entries = &feeds.catalogue;
	let link = |entry: &Entry| Link::from(entry.card(params.base_url));
	let ranked = |stats: &[Stat], count: usize| -> Vec<Link> {
		stats
			.iter()
			.filter_map(|stat| entries.iter().find(|entry| entry.id == stat.manga_id))
			.map(link)
			.take(count)
			.collect()
	};
	let featured = |entries: Vec<&Entry>| HomeComponentValue::BigScroller {
		entries: entries
			.into_iter()
			.map(|entry| {
				let score = feeds
					.ratings
					.ratings
					.iter()
					.find(|stat| stat.manga_id == entry.id)
					.map(|stat| stat.score);
				entry.featured(params.base_url, score)
			})
			.collect(),
		auto_scroll_interval: Some(5.0),
	};
	let scroller = |entries: Vec<Link>, listing| HomeComponentValue::Scroller { entries, listing };
	match row {
		Row::Pinned => featured(
			entries
				.iter()
				.filter(|entry| feeds.pinned.pintoons.contains(&entry.id))
				.collect(),
		),
		Row::Newest => {
			let mut newest: Vec<_> = entries.iter().collect();
			newest.sort_unstable_by_key(|entry| Reverse(entry.created()));
			newest.truncate(10);
			featured(newest)
		}
		Row::TopRated => HomeComponentValue::MangaList {
			ranking: true,
			page_size: Some(3),
			entries: ranked(&feeds.ratings.ratings, 9),
			listing: None,
		},
		Row::Popular => scroller(ranked(&feeds.popular, 10), None),
		Row::OnSale => scroller(ranked(&feeds.sales.sales, ROW_SIZE), listing("sale", title)),
		Row::Completed => scroller(
			entries
				.iter()
				.filter(|entry| entry.status() == MangaStatus::Completed)
				.map(link)
				.take(ROW_SIZE)
				.collect(),
			listing("completed", title),
		),
		Row::Novels => scroller(
			entries
				.iter()
				.filter(|entry| entry.is_novel())
				.map(link)
				.take(ROW_SIZE)
				.collect(),
			listing("novels", title),
		),
		Row::Updates => updates(params, &feeds.latest, false, listing("latest", title)),
		Row::NovelUpdates => updates(params, &feeds.latest, true, listing("novels", title)),
	}
}

pub fn components(params: &Params, mut feeds: Feeds) -> Vec<HomeComponent> {
	let excluded = settings::excluded_genres();
	feeds
		.catalogue
		.retain(|entry| !entry.has_any_genre(&excluded));
	feeds
		.latest
		.retain(|series| !series.has_any_genre(&excluded));
	params
		.home_rows
		.iter()
		.map(|(title, row)| (title, fill(params, title, *row, &feeds)))
		.filter(|(_, value)| match value {
			HomeComponentValue::BigScroller { entries, .. } => !entries.is_empty(),
			HomeComponentValue::MangaChapterList { entries, .. } => !entries.is_empty(),
			HomeComponentValue::MangaList { entries, .. } => !entries.is_empty(),
			HomeComponentValue::Scroller { entries, .. } => !entries.is_empty(),
			_ => false,
		})
		.map(|(title, value)| HomeComponent {
			title: Some(String::from(*title)),
			subtitle: None,
			value,
		})
		.collect()
}

fn feed<T: Default>(
	response: Option<core::result::Result<Response, RequestError>>,
	read: fn(Response) -> Result<T>,
	failure: &mut Option<AidokuError>,
) -> T {
	let Some(response) = response else {
		return T::default();
	};
	response
		.map_err(AidokuError::from)
		.and_then(check_response)
		.and_then(read)
		.unwrap_or_else(|error| {
			*failure = Some(error);
			T::default()
		})
}

pub fn get_home(params: &Params) -> Result<HomeLayout> {
	send_partial_result(&HomePartialResult::Layout(HomeLayout {
		components: params
			.home_rows
			.iter()
			.map(|(title, row)| HomeComponent {
				title: Some(String::from(*title)),
				subtitle: None,
				value: match row {
					Row::Pinned | Row::Newest => HomeComponentValue::empty_big_scroller(),
					Row::TopRated => HomeComponentValue::empty_manga_list(),
					Row::Updates | Row::NovelUpdates => {
						HomeComponentValue::empty_manga_chapter_list()
					}
					_ => HomeComponentValue::empty_scroller(),
				},
			})
			.collect(),
	}));

	let api = |path: &str| Request::get(format!("{}{path}", params.base_url));
	let mut requests = vec![
		api("/api/manga-list")?,
		rsc::request(params, "/")?,
		api("/PT.json")?,
		api("/api/manga-ratings?limit=100&minRatings=1")?,
		api("/api/manga-views?limit=10&orderBy=total_chapter_views")?,
	];
	if params.home_rows.iter().any(|(_, row)| *row == Row::OnSale) {
		requests.push(api("/api/manga-on-sale")?);
	}
	let mut failure = None;
	let mut responses = Request::send_all(requests).into_iter();
	let feeds = Feeds {
		catalogue: feed(responses.next(), Response::get_json_owned, &mut failure),
		latest: rsc::objects(
			&feed(
				responses.next(),
				|response| response.get_string(),
				&mut failure,
			),
			&["has_chapters", "chapters"],
		),
		pinned: feed(responses.next(), Response::get_json_owned, &mut failure),
		ratings: feed(responses.next(), Response::get_json_owned, &mut failure),
		popular: feed(responses.next(), Response::get_json_owned, &mut failure),
		sales: feed(responses.next(), Response::get_json_owned, &mut failure),
	};
	let components = components(params, feeds);
	if components.is_empty() {
		return Err(failure.unwrap_or_else(|| error!("No home sections")));
	}
	Ok(HomeLayout { components })
}
