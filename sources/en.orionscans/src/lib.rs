#![no_std]
use aidoku::{Source, prelude::*};
use iken::{Iken, Impl, Params};

const BASE_URL: &str = "https://orion-scans.com";
const API_URL: &str = "https://api.orion-scans.com";

struct OrionScans;

impl Impl for OrionScans {
	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: BASE_URL.into(),
			api_url: API_URL.into(),
			..Default::default()
		}
	}
}

register_source!(
	Iken<OrionScans>,
	Home,
	DeepLinkHandler,
	ImageRequestProvider
);
