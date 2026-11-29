#![no_std]
use aidoku::{Source, prelude::*};
use iken::{Iken, Impl, Params};

const BASE_URL: &str = "https://kencomics.com";
const API_URL: &str = "https://api.kencomics.com";

struct KenScans;

impl Impl for KenScans {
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

register_source!(Iken<KenScans>, Home, DeepLinkHandler, ImageRequestProvider);
