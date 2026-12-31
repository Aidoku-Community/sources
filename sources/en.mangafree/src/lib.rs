#![no_std]
use aidoku::{Source, Viewer, prelude::*};
use madara::{Impl, LoadMoreStrategy, Madara, Params};

const BASE_URL: &str = "https://eggplants.net";

struct Eggplants;

impl Impl for Eggplants {
	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: BASE_URL.into(),
			use_new_chapter_endpoint: true,
			use_load_more_request: LoadMoreStrategy::Never,
			// Nearly every series is a webtoon, and none carries a type.
			viewer_override: Some(Viewer::Webtoon),
			..Default::default()
		}
	}
}

register_source!(
	Madara<Eggplants>,
	ListingProvider,
	Home,
	DeepLinkHandler,
	ImageRequestProvider
);
