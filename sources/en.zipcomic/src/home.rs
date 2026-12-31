use super::*;
use aidoku::{
	HomeComponent, HomeComponentValue, HomeLayout, HomePartialResult, Listing, ListingProvider,
	imports::std::send_partial_result,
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

#[derive(Deserialize)]
pub struct Genre {
	pub key: String,
	pub title: String,
}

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

// Genre pages use the same server-rendered cards as the homepage/search.
// Parse only content after checking the normal site layout, never challenge HTML.
fn native_list(html: Document, page: i32) -> Option<Snapshot> {
	html.select_first("#main-container")?;
	let mut data = Snapshot {
		state: "ready".into(),
		..Default::default()
	};
	for image in html.select("img.img-responsive")? {
		let src = image.attr("abs:src")?;
		if !src.contains("/img/") {
			continue;
		}
		let Some(key) = image
			.parent()
			.and_then(|a| a.attr("abs:href"))
			.and_then(|url| parsing::series_key(&url).map(ToString::to_string))
		else {
			continue;
		};
		if data.cards.iter().any(|card| card.key == key) {
			continue;
		}
		let title = image
			.attr("alt")
			.filter(|v| !v.trim().is_empty())
			.unwrap_or_else(|| key.clone());
		data.cards.push(Card {
			key,
			title,
			cover: Some(src),
		});
	}
	let next = format!("p={}", page.max(1) + 1);
	data.next = html.select(".pagination a")?.any(|a| {
		a.attr("href")
			.is_some_and(|href| href.split(['?', '&', '#']).any(|part| part == next))
	});
	Some(data)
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
		let mut placeholders = components.clone();
		placeholders.extend(
			genres
				.iter()
				.map(|genre| rail(genre.title.clone(), Vec::new(), Some(listing(genre)))),
		);
		send_partial_result(&HomePartialResult::Layout(HomeLayout {
			components: placeholders,
		}));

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
					None => load(&genre_url(&genre.key, 1).unwrap(), Kind::List).ok(),
				};
				if let Some(data) = data {
					let component = rail(genre.title.clone(), data.cards, Some(listing(genre)));
					send_partial_result(&HomePartialResult::Component(component.clone()));
					components.push(component);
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
