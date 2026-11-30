#![no_std]
use aidoku::{Source, Viewer, prelude::*};
use madara::{Impl, LoadMoreStrategy, Madara, Params};

const BASE_URL: &str = "https://mangafree.info";

struct MangaFree;

impl Impl for MangaFree {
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
	Madara<MangaFree>,
	ListingProvider,
	Home,
	DynamicFilters,
	DeepLinkHandler,
	ImageRequestProvider
);
