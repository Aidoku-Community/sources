#![no_std]
use aidoku::{Source, prelude::*};
use mangathemesia::{Impl, MangaThemesia, Params};

const BASE_URL: &str = "https://arenascan.com";

struct ArenaScans;

impl Impl for ArenaScans {
	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: BASE_URL.into(),
			date_format: "MMM d, yyyy".into(),
			// The template's fallbacks for these also match the alternative titles above them.
			series_artist_selector: ".tsinfo .imptdt:contains(Artist) i".into(),
			series_author_selector: ".tsinfo .imptdt:contains(Author) i".into(),
			series_status_selector: ".tsinfo .imptdt:contains(Status) i".into(),
			series_genre_selector: ".mgen a".into(),
			..Default::default()
		}
	}
}

register_source!(
	MangaThemesia<ArenaScans>,
	Home,
	ImageRequestProvider,
	DeepLinkHandler
);
