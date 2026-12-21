use crate::{
	MangaFire,
	helpers::api_get_all,
	models::{ApiManga, ApiResponse},
	settings,
};
use aidoku::{
	Chapter, Home, HomeComponent, HomeComponentValue, HomeLayout, HomePartialResult, Listing,
	Manga, MangaWithChapter, Result,
	alloc::{String, Vec, borrow::Cow, string::ToString, vec},
	imports::std::send_partial_result,
	prelude::*,
};

const POPULAR: &str = "popular";
const FOLLOWS: &str = "follows";
const LATEST: &str = "latest";

// Matches the sections and menu lists on the site's home page.
fn listing_name(id: &str) -> Option<&'static str> {
	match id {
		POPULAR => Some("Most Recent Popular"),
		FOLLOWS => Some("Most Follows · New Comics"),
		LATEST => Some("Latest Updates"),
		"trending-manga" => Some("Trending Manga"),
		"trending-webtoon" => Some("Trending Webtoon"),
		_ => None,
	}
}

fn listing(id: &str) -> Option<Listing> {
	listing_name(id).map(|name| Listing {
		id: id.into(),
		name: name.into(),
		..Default::default()
	})
}

type Params = Vec<(Cow<'static, str>, Cow<'static, str>)>;

// The top lists don't paginate, so only the titles lists take a page and languages.
pub fn list_params(id: &str, page: i32, limit: &str) -> Result<(&'static str, Params)> {
	let mut params: Params = vec![("limit".into(), limit.to_string().into())];
	let path = match id {
		POPULAR | FOLLOWS => {
			params.push(("type".into(), String::from(id).into()));
			params.push(("days".into(), "1".into()));
			"/titles/top"
		}
		LATEST => {
			params.push(("order[chapter_updated_at]".into(), "desc".into()));
			params.push(("hot".into(), "1".into()));
			"/titles"
		}
		"trending-manga" => {
			params.push(("types[]".into(), "manga".into()));
			params.push(("order[views_7d]".into(), "desc".into()));
			"/titles"
		}
		"trending-webtoon" => {
			params.push(("types[]".into(), "manhwa".into()));
			params.push(("types[]".into(), "manhua".into()));
			params.push(("order[views_7d]".into(), "desc".into()));
			"/titles"
		}
		_ => bail!("Unknown listing"),
	};
	if path == "/titles" {
		params.push(("page".into(), page.to_string().into()));
		for lang in settings::get_languages()? {
			params.push(("languages[]".into(), lang.into()));
		}
	}
	for rating in settings::get_content_ratings()? {
		params.push(("content_ratings[]".into(), rating.into()));
	}
	Ok((path, params))
}

impl Home for MangaFire {
	fn get_home(&self) -> Result<HomeLayout> {
		send_partial_result(&HomePartialResult::Layout(HomeLayout {
			components: vec![
				HomeComponent {
					title: listing_name(POPULAR).map(Into::into),
					subtitle: None,
					value: HomeComponentValue::empty_scroller(),
				},
				HomeComponent {
					title: listing_name(FOLLOWS).map(Into::into),
					subtitle: None,
					value: HomeComponentValue::empty_scroller(),
				},
				HomeComponent {
					title: listing_name(LATEST).map(Into::into),
					subtitle: Some("Fresh Chapters".into()),
					value: HomeComponentValue::empty_manga_chapter_list(),
				},
			],
		}));

		let (popular_path, popular_params) = list_params(POPULAR, 1, "30")?;
		let (follows_path, follows_params) = list_params(FOLLOWS, 1, "30")?;
		let (latest_path, latest_params) = list_params(LATEST, 1, "30")?;
		let [popular, follows, latest] = api_get_all::<ApiResponse<ApiManga>, _>([
			(popular_path, &popular_params),
			(follows_path, &follows_params),
			(latest_path, &latest_params),
		])?;

		let scroller = |id: &str, response: ApiResponse<ApiManga>| HomeComponent {
			title: listing_name(id).map(Into::into),
			subtitle: None,
			value: HomeComponentValue::Scroller {
				entries: response
					.data
					.into_iter()
					.map(Manga::from)
					.map(Into::into)
					.collect(),
				listing: listing(id),
			},
		};

		let components = vec![
			scroller(POPULAR, popular),
			scroller(FOLLOWS, follows),
			HomeComponent {
				title: listing_name(LATEST).map(Into::into),
				subtitle: Some("Fresh Chapters".into()),
				value: HomeComponentValue::MangaChapterList {
					page_size: Some(5),
					entries: latest
						.data
						.into_iter()
						.map(|item| {
							let chapter_number = item.latest_chapter;
							MangaWithChapter {
								manga: item.into(),
								chapter: Chapter {
									chapter_number,
									..Default::default()
								},
							}
						})
						.collect(),
					listing: listing(LATEST),
				},
			},
		];

		Ok(HomeLayout { components })
	}
}
