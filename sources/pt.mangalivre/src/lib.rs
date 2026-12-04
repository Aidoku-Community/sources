#![no_std]
use aidoku::{Source, prelude::*};
use madara::{Impl, LoadMoreStrategy, Madara, Params};

const BASE_URL: &str = "https://mangalivre.to";

struct ManagLivre;

impl Impl for ManagLivre {
	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: BASE_URL.into(),
			use_new_chapter_endpoint: true,
			// Search has no second page; the load-more request does.
			use_load_more_request: LoadMoreStrategy::Always,
			datetime_format: "MMMM dd, yyyy".into(),
			datetime_locale: "pt_BR".into(),
			..Default::default()
		}
	}
}

register_source!(
	Madara<ManagLivre>,
	ListingProvider,
	ImageRequestProvider,
	DeepLinkHandler
);
