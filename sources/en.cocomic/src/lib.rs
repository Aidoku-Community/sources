#![no_std]
mod helpers;
mod models;

use aidoku::{
	ContentRating, HomeComponent, HomeComponentValue, HomeLayout, Link, Manga, MangaStatus,
	PageContext, Result, Source, Viewer,
	alloc::{String, Vec, format},
	imports::{
		html::Document,
		net::{Request, TimeUnit, set_rate_limit},
	},
	prelude::*,
};
use helpers::{BASE_URL, abs_url, listing, swimlane_latest, swimlane_manga, trending};
use madara::{Impl, LoadMoreStrategy, Madara, Params};

struct Cocomic;

impl Impl for Cocomic {
	fn new() -> Self {
		set_rate_limit(1, 2, TimeUnit::Seconds);
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: BASE_URL.into(),
			use_new_chapter_endpoint: true,
			use_load_more_request: LoadMoreStrategy::Never,
			default_viewer: Viewer::Webtoon,
			genre_endpoint: "/?s=&post_type=wp-manga".into(),
			details_title_selector: "h1.asura-series-title".into(),
			details_cover_selector: "img.asura-poster-img".into(),
			details_author_selector: ".asura-chip-author .author-name-text".into(),
			details_artist_selector: ".asura-chip:has(.chip-label:contains(Artist)) .chip-val"
				.into(),
			details_description_selector: ".asura-synopsis-content".into(),
			// Chapter numbers are filed as genres (`/manga-genre/ch-133/`).
			details_tag_selector: "a.asura-genre-tag:not([href*='/manga-genre/ch-'])".into(),
			details_status_selector: ".asura-badge-status".into(),
			details_type_selector: ".asura-hero-badge-type".into(),
			page_list_selector: "div.asura-stream-images img".into(),
			..Default::default()
		}
	}

	fn modify_request(&self, _params: &Params, request: Request) -> Result<Request> {
		Ok(request
			.header("Referer", &format!("{BASE_URL}/"))
			.header("Cookie", "wpmanga-adault=1"))
	}

	fn get_manga_status(&self, str: &str) -> MangaStatus {
		match str.to_ascii_lowercase().as_str() {
			"ongoing" | "on-going" | "updating" => MangaStatus::Ongoing,
			"completed" => MangaStatus::Completed,
			"on hold" | "hiatus" => MangaStatus::Hiatus,
			"canceled" | "cancelled" | "dropped" => MangaStatus::Cancelled,
			_ => MangaStatus::Unknown,
		}
	}

	fn get_manga_content_rating(&self, _html: &Document, manga: &Manga) -> ContentRating {
		let Some(ref tags) = manga.tags else {
			return ContentRating::Safe;
		};
		let mut suggestive = false;
		for tag in tags {
			match tag.to_ascii_lowercase().as_str() {
				"18" | "18+" | "adult" | "hentai" | "pornographic" | "smut" => {
					return ContentRating::NSFW;
				}
				"ecchi" | "mature" | "soft yaoi" | "soft yuri" | "yaoi" | "yaoibl" | "yuri" => {
					suggestive = true;
				}
				_ => {}
			}
		}
		if suggestive {
			ContentRating::Suggestive
		} else {
			ContentRating::Safe
		}
	}

	fn get_image_request(
		&self,
		params: &Params,
		url: String,
		_context: Option<PageContext>,
	) -> Result<Request> {
		let url = abs_url(&url).unwrap_or(url);
		self.modify_request(params, Request::get(url)?)
	}

	fn get_home(&self, params: &Params) -> Result<HomeLayout> {
		let home = self
			.modify_request(params, Request::get(format!("{BASE_URL}/"))?)?
			.html()?;
		let links = |heading: &str| -> Vec<Link> {
			swimlane_manga(&home, heading)
				.into_iter()
				.map(Into::into)
				.collect()
		};
		let row = |title: &str, value| HomeComponent {
			title: Some(title.into()),
			subtitle: None,
			value,
		};
		let mut components = Vec::new();

		let featured = trending(&home, |text| self.get_manga_status(text));
		if !featured.is_empty() {
			components.push(row(
				"Trending",
				HomeComponentValue::BigScroller {
					entries: featured,
					auto_scroll_interval: Some(6.0),
				},
			));
		}

		let popular = links("Popular Manga");
		if !popular.is_empty() {
			components.push(row(
				"Popular Manga (Week)",
				HomeComponentValue::MangaList {
					ranking: true,
					page_size: Some(4),
					entries: popular,
					listing: Some(listing("views", "Popular Manga")),
				},
			));
		}

		for (heading, id) in [("Trending Now", "trending"), ("New Comics", "new-manga")] {
			let entries = links(heading);
			if !entries.is_empty() {
				components.push(row(
					heading,
					HomeComponentValue::Scroller {
						entries,
						listing: Some(listing(id, heading)),
					},
				));
			}
		}

		let latest = swimlane_latest(&home, "Latest Updates");
		if !latest.is_empty() {
			components.push(row(
				"Latest Updates",
				HomeComponentValue::MangaChapterList {
					page_size: Some(5),
					entries: latest,
					listing: Some(listing("latest", "Latest Updates")),
				},
			));
		}

		for heading in ["Smut", "Manhwa", "Manhua", "Action", "Manga", "Yaoi / BL"] {
			let entries = links(heading);
			if !entries.is_empty() {
				components.push(row(
					heading,
					HomeComponentValue::Scroller {
						entries,
						listing: None,
					},
				));
			}
		}

		Ok(HomeLayout { components })
	}
}

register_source!(
	Madara<Cocomic>,
	Home,
	ListingProvider,
	DeepLinkHandler,
	ImageRequestProvider
);
