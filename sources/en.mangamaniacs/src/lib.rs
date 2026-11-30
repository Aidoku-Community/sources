#![no_std]
use aidoku::{Source, Viewer, prelude::*};
use madara::{Impl, LoadMoreStrategy, Madara, Params};

const BASE_URL: &str = "https://mangamaniacs.org";

struct MangaManiacs;

impl Impl for MangaManiacs {
	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: BASE_URL.into(),
			default_viewer: Viewer::Webtoon,
			use_load_more_request: LoadMoreStrategy::Never,
			..Default::default()
		}
	}
}

register_source!(
	Madara<MangaManiacs>,
	ListingProvider,
	Home,
	DynamicFilters,
	DeepLinkHandler,
	ImageRequestProvider
);
