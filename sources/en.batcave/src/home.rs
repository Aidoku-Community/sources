use crate::{BASE_URL, BatCave, BatCaveHtml, discovery, guides};
use aidoku::{
	Home, HomeLayout, HomePartialResult, Listing, ListingProvider, MangaPageResult, Result,
	alloc::{String, Vec, vec},
	imports::{defaults::defaults_get, net::Request, std::send_partial_result},
	prelude::*,
};

impl Home for BatCave {
	fn get_home(&self) -> Result<HomeLayout> {
		let html = Request::get(BASE_URL)?.batcave_html()?;
		let components = discovery::home_sections(&html);
		if components.is_empty() {
			bail!("BatCave's home page had no comics. Verify BatCave Access and retry.")
		}
		let selected = defaults_get::<Vec<String>>("homeGenres").unwrap_or_else(|| {
			discovery::DEFAULT_GENRES
				.iter()
				.map(|s| String::from(*s))
				.collect()
		});
		let genres = discovery::selected_genres(&html, &selected);
		// Publish useful content before fetching bounded genre previews.
		let partial = HomePartialResult::Layout(HomeLayout { components });
		send_partial_result(&partial);
		let mut components = match partial {
			HomePartialResult::Layout(layout) => layout.components,
			HomePartialResult::Component(component) => vec![component],
		};
		for listing in genres {
			let Some(url) = discovery::listing_url(&listing, 1) else {
				continue;
			};
			let data = Request::get(url)?
				.timeout(8.0)
				.batcave_html()
				.and_then(|html| {
					let mut entries = discovery::parse_listing(&html, &listing, 1)?.entries;
					entries.truncate(discovery::PREVIEW_SIZE);
					Ok(discovery::preview_links(&html, entries))
				});
			if let Ok(links) = data
				&& let Some(component) = discovery::reel(listing.name.clone(), links, Some(listing))
			{
				let partial = HomePartialResult::Component(component);
				send_partial_result(&partial);
				if let HomePartialResult::Component(component) = partial {
					components.push(component);
				}
			}
		}
		Ok(HomeLayout { components })
	}
}

impl ListingProvider for BatCave {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		match listing.id.as_str() {
			"starter-guides" => return guides::catalog(true, None, page),
			"community-guides" => return guides::catalog(false, None, page),
			id if discovery::is_catalog_listing(id) => {
				let html = discovery::catalog_request(id, page)?
					.timeout(15.0)
					.batcave_html()?;
				return discovery::parse_catalog(&html, page);
			}
			_ => {}
		}
		let url =
			discovery::listing_url(&listing, page).ok_or(error!("Invalid BatCave listing"))?;
		let html = Request::get(url)?.timeout(15.0).batcave_html()?;
		discovery::parse_listing(&html, &listing, page)
	}
}
