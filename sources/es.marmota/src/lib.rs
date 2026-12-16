#![no_std]
use aidoku::{
	PageContext, Result, Source, Viewer, alloc::String, imports::net::Request, prelude::*,
};
use madara::{Impl, LoadMoreStrategy, Madara, Params};

const BASE_URL: &str = "https://marmota.me";

struct Marmota;

impl Impl for Marmota {
	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: BASE_URL.into(),
			source_path: "comic".into(),
			use_new_chapter_endpoint: true,
			use_load_more_request: LoadMoreStrategy::Never,
			default_viewer: Viewer::LeftToRight,
			datetime_format: "d 'de' MMMM 'de' yyyy".into(),
			datetime_locale: "es".into(),
			details_status_selector: ".summary-heading:contains(Estado) + div".into(),
			details_type_selector: ".summary-heading:contains(Tipo) + div".into(),
			..Default::default()
		}
	}

	fn get_image_request(
		&self,
		params: &Params,
		url: String,
		context: Option<PageContext>,
	) -> Result<Request> {
		// Older uploads still have HTTP URLs in data-src.
		let url = url.replacen("http://marmota.me/", "https://marmota.me/", 1);
		let referer = context
			.as_ref()
			.and_then(|c| c.get("Referer"))
			.map_or(params.base_url.as_ref(), String::as_str);
		Ok(Request::get(url)?.header("Referer", referer))
	}
}

register_source!(
	Madara<Marmota>,
	ListingProvider,
	Home,
	DeepLinkHandler,
	ImageRequestProvider
);
