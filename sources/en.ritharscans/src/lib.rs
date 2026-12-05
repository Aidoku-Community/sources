#![no_std]
use aidoku::{Source, prelude::*};
use keyoapp::{Feed, ImplLivewire, KeyoappLivewire, Layout, Params};

const BASE_URL: &str = "https://ritharscans.com";

struct RitharScans;

impl ImplLivewire for RitharScans {
	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: BASE_URL.into(),
			home_rows: &[
				("Featured", Feed::Featured, Layout::Row),
				("Popular", Feed::Heading, Layout::Row),
				("Latest Chapters", Feed::Heading, Layout::Chapters),
				("The Best", Feed::Heading, Layout::Ranked(5)),
			],
			..Default::default()
		}
	}
}

register_source!(KeyoappLivewire<RitharScans>, Home, DeepLinkHandler);
