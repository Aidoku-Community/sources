use crate::{
	API_URL, WeTriedTls,
	models::{Collection, Paginated, Rankings, Series},
	settings,
};
use aidoku::{
	AidokuError, Home, HomeComponent, HomeComponentValue, HomeLayout, Link, Listing,
	MangaWithChapter, Result,
	alloc::{Vec, vec},
	imports::net::{Request, RequestError, Response},
	prelude::*,
	serde::de::DeserializeOwned,
};
use core::mem::take;

#[derive(Default)]
pub struct Feeds {
	pub featured: Option<Vec<Series>>,
	pub comics: Option<Paginated<Series>>,
	pub rankings: Option<Rankings>,
	pub latest: Option<Paginated<Series>>,
	pub sty_approved: Option<Collection>,
	pub award_winning: Option<Collection>,
}

pub fn layout(feeds: Feeds) -> HomeLayout {
	let listing = |id: &str, name: &str| {
		Some(Listing {
			id: id.into(),
			name: name.into(),
			..Default::default()
		})
	};
	let label_novels = settings::label_novels();
	let show_locked = settings::show_locked();
	let links = |series: Vec<Series>| -> Vec<Link> {
		series
			.into_iter()
			.map(|series| series.manga(label_novels).into())
			.collect()
	};
	let scroller = |series: Option<Vec<Series>>, listing| HomeComponentValue::Scroller {
		entries: links(series.unwrap_or_default()),
		listing,
	};
	let (new, ongoing, completed) = feeds
		.rankings
		.map(|rankings| {
			(
				rankings.new,
				rankings.ongoing.weekly,
				rankings.completed.all,
			)
		})
		.unwrap_or_default();
	let latest = feeds
		.latest
		.into_iter()
		.flat_map(|latest| latest.data)
		.filter_map(|mut series| {
			let chapter = take(&mut series.chapters)
				.into_iter()
				.find(|chapter| show_locked || chapter.price == 0)?;
			Some(MangaWithChapter {
				manga: series.manga(label_novels),
				chapter: chapter.into(),
			})
		})
		.collect();
	let components = vec![
		("Featured", scroller(feeds.featured, None)),
		(
			"Comics",
			scroller(
				feeds.comics.map(|comics| comics.data),
				listing("Comic", "Comics"),
			),
		),
		(
			"Top Ongoing (Week)",
			HomeComponentValue::MangaList {
				ranking: true,
				page_size: Some(4),
				entries: links(ongoing),
				listing: None,
			},
		),
		("Top New", scroller(Some(new), None)),
		("Top Completed (All Time)", scroller(Some(completed), None)),
		(
			"Latest Updates",
			HomeComponentValue::MangaChapterList {
				page_size: Some(5),
				entries: latest,
				listing: listing("latest", "Latest Updates"),
			},
		),
		(
			"Sty Approved",
			scroller(feeds.sty_approved.map(|list| list.series), None),
		),
		(
			"Award-Winning Novels",
			scroller(feeds.award_winning.map(|list| list.series), None),
		),
	];
	HomeLayout {
		components: components
			.into_iter()
			.filter(|(_, value)| match value {
				HomeComponentValue::Scroller { entries, .. }
				| HomeComponentValue::MangaList { entries, .. } => !entries.is_empty(),
				HomeComponentValue::MangaChapterList { entries, .. } => !entries.is_empty(),
				_ => true,
			})
			.map(|(title, value)| HomeComponent {
				title: Some(title.into()),
				subtitle: None,
				value,
			})
			.collect(),
	}
}

fn read<T: DeserializeOwned>(
	responses: &mut impl Iterator<Item = core::result::Result<Response, RequestError>>,
	error: &mut Option<AidokuError>,
) -> Option<T> {
	responses
		.next()?
		.map_err(AidokuError::from)
		.and_then(|response| response.get_json_owned())
		.map_err(|failure| *error = Some(failure))
		.ok()
}

impl Home for WeTriedTls {
	fn get_home(&self) -> Result<HomeLayout> {
		let requests = [
			"/new",
			"/latest?series_type=Comic",
			"/rankings",
			"/latest?perPage=24",
			"/collections/sty-approved",
			"/collections/award-winning-novels",
		]
		.into_iter()
		.map(|path| Ok(Request::get(format!("{API_URL}{path}"))?))
		.collect::<Result<Vec<_>>>()?;
		let mut responses = Request::send_all(requests).into_iter();
		let mut error = None;
		let layout = layout(Feeds {
			featured: read(&mut responses, &mut error),
			comics: read(&mut responses, &mut error),
			rankings: read(&mut responses, &mut error),
			latest: read(&mut responses, &mut error),
			sty_approved: read(&mut responses, &mut error),
			award_winning: read(&mut responses, &mut error),
		});
		match error {
			Some(error) if layout.components.is_empty() => Err(error),
			_ => Ok(layout),
		}
	}
}
