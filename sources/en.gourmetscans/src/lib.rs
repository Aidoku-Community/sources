#![no_std]
mod home;

use aidoku::{
	FilterValue, HomeLayout, Listing, MangaPageResult, Result, Source, Viewer,
	alloc::{Vec, vec},
	imports::net::Request,
	prelude::*,
};
use madara::{Impl, LoadMoreStrategy, Madara, Params, helpers};

const BASE_URL: &str = "https://gourmetsupremacy.com";

struct GourmetScans;

impl GourmetScans {
	fn completed(&self, params: &Params, page: i32) -> Result<MangaPageResult> {
		self.get_search_manga_list(
			params,
			None,
			page,
			vec![FilterValue::MultiSelect {
				id: "status[]".into(),
				included: vec!["end".into()],
				excluded: Vec::new(),
			}],
		)
	}
}

impl Impl for GourmetScans {
	fn new() -> Self {
		Self
	}

	fn params(&self) -> Params {
		Params {
			base_url: BASE_URL.into(),
			source_path: "project".into(),
			use_load_more_request: LoadMoreStrategy::Never,
			default_viewer: Viewer::Webtoon,
			..Default::default()
		}
	}

	fn get_manga_list(
		&self,
		params: &Params,
		listing: Listing,
		page: i32,
	) -> Result<MangaPageResult> {
		match listing.id.as_str() {
			"completed" => self.completed(params, page),
			"latest" => self.get_search_manga_list(
				params,
				None,
				page,
				vec![FilterValue::Sort {
					id: params.order_parameter.clone().into(),
					index: 1,
					ascending: false,
				}],
			),
			_ => bail!("Unknown listing"),
		}
	}

	fn get_home(&self, params: &Params) -> Result<HomeLayout> {
		let homepage = helpers::get_html(Request::get(BASE_URL)?);
		let completed = self.completed(params, 1);
		home::parse(params, homepage, completed)
	}
}

register_source!(
	Madara<GourmetScans>,
	ListingProvider,
	Home,
	DynamicFilters,
	DeepLinkHandler,
	ImageRequestProvider
);
