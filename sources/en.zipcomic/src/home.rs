use crate::{
	BASE_URL, REFERER, ZipComic,
	helpers::{load, native_list, session_request},
	models::*,
	parsing,
};
use aidoku::{
	Home, HomeComponent, HomeComponentValue, HomeLayout, HomePartialResult, Listing,
	ListingProvider, Manga, MangaPageResult, Result,
	alloc::{String, Vec, vec},
	imports::{defaults::defaults_get, net::Request, std::send_partial_result},
	prelude::*,
};

const DEFAULT_GENRES: &[&str] = &[
	"adventure",
	"action",
	"superhero",
	"fantasy",
	"sci-fi",
	"horror",
	"comedy",
	"movies-tv",
];

fn genre_url(key: &str, page: i32) -> Option<String> {
	parsing::item_url(key)?;
	Some(format!("{BASE_URL}/genre/{key}?p={}", page.max(1)))
}

fn listing(genre: &Genre) -> Listing {
	Listing {
		id: genre.key.clone(),
		name: genre.title.clone(),
		..Default::default()
	}
}

fn rail(title: String, cards: Vec<Card>, listing: Option<Listing>) -> HomeComponent {
	HomeComponent {
		title: Some(title),
		value: HomeComponentValue::Scroller {
			entries: cards.into_iter().map(Manga::from).map(Into::into).collect(),
			listing,
		},
		..Default::default()
	}
}

impl Home for ZipComic {
	fn get_home(&self) -> Result<HomeLayout> {
		let data = load(REFERER, Kind::List)?;
		let selected = defaults_get::<Vec<String>>("homeGenres")
			.unwrap_or_else(|| DEFAULT_GENRES.iter().map(|key| (*key).into()).collect());
		let genres: Vec<_> = data
			.genres
			.into_iter()
			.filter(|genre| selected.contains(&genre.key))
			.collect();
		let mut components = vec![rail("Latest Updates".into(), data.cards, None)];
		components.extend(
			genres
				.iter()
				.map(|genre| rail(genre.title.clone(), Vec::new(), Some(listing(genre)))),
		);
		// Show a placeholder for each genre, then keep only the loaded section.
		let partial = HomePartialResult::Layout(HomeLayout { components });
		send_partial_result(&partial);
		let mut components = match partial {
			HomePartialResult::Layout(layout) => layout.components,
			HomePartialResult::Component(component) => vec![component],
		};
		components.truncate(1);

		// Limit parallel website requests; publish completed rails between batches.
		for batch in genres.chunks(4) {
			let requests = batch
				.iter()
				.map(|genre| {
					let url = genre_url(&genre.key, 1).ok_or(error!("Invalid ZipComic genre"))?;
					Ok(session_request(&url)?.timeout(10.0))
				})
				.collect::<Result<Vec<_>>>()?;
			for (genre, response) in batch.iter().zip(Request::send_all(requests)) {
				let data = response
					.ok()
					.and_then(|response| response.get_html().ok())
					.and_then(|html| native_list(html, 1));
				let data = match data {
					Some(data) => Some(data),
					None => {
						let url =
							genre_url(&genre.key, 1).ok_or(error!("Invalid ZipComic genre"))?;
						load(&url, Kind::List).ok()
					}
				};
				if let Some(data) = data {
					let component = rail(genre.title.clone(), data.cards, Some(listing(genre)));
					let partial = HomePartialResult::Component(component);
					send_partial_result(&partial);
					if let HomePartialResult::Component(component) = partial {
						components.push(component);
					}
				}
			}
		}
		Ok(HomeLayout { components })
	}
}

impl ListingProvider for ZipComic {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		let url = genre_url(&listing.id, page).ok_or(error!("Invalid ZipComic genre"))?;
		let data = session_request(&url)
			.ok()
			.and_then(|request| request.timeout(10.0).html().ok())
			.and_then(|html| native_list(html, page));
		let data = match data {
			Some(data) => data,
			None => load(&url, Kind::List)?,
		};
		Ok(MangaPageResult {
			entries: data.cards.into_iter().map(Manga::from).collect(),
			has_next_page: data.next,
		})
	}
}
