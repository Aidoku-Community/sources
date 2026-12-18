use crate::{
	MangaFire,
	helpers::{api_request, parse_response},
	models::{ApiManga, ApiResponse},
	settings,
};
use aidoku::{
	Chapter, Home, HomeComponent, HomeLayout, HomePartialResult, Manga, MangaWithChapter, Result,
	alloc::vec,
	imports::{
		net::{Request, RequestError, Response},
		std::send_partial_result,
	},
};

impl Home for MangaFire {
	fn get_home(&self) -> Result<HomeLayout> {
		// send basic home layout
		send_partial_result(&HomePartialResult::Layout(HomeLayout {
			components: vec![
				HomeComponent {
					title: Some("Trending".into()),
					subtitle: Some("Trending Now".into()),
					value: aidoku::HomeComponentValue::empty_scroller(),
				},
				HomeComponent {
					title: Some("Latest Updates".into()),
					subtitle: Some("Fresh Chapters".into()),
					value: aidoku::HomeComponentValue::empty_manga_chapter_list(),
				},
			],
		}));

		let mut latest_params = vec![
			("order[chapter_updated_at]".into(), "desc".into()),
			("hot".into(), "1".into()),
			("page".into(), "1".into()),
			("limit".into(), "30".into()),
		];
		for lang in settings::get_languages()? {
			latest_params.push(("languages[]".into(), lang.into()));
		}

		let responses: [core::result::Result<Response, RequestError>; 2] = Request::send_all([
			api_request(
				"/titles/top",
				&[
					("type".into(), "trending".into()),
					("days".into(), "1".into()),
					("limit".into(), "30".into()),
				],
			)?,
			api_request("/titles", &latest_params)?,
		])
		.try_into()
		.expect("requests vec length should be 2");
		let [trending_res, latest_res] = responses;

		let components = vec![
			HomeComponent {
				title: Some("Trending".into()),
				subtitle: Some("Trending Now".into()),
				value: aidoku::HomeComponentValue::Scroller {
					entries: parse_response::<ApiResponse<ApiManga>>(trending_res?).map(
						|json| {
							json.data
								.into_iter()
								.map(Manga::from)
								.map(Into::into)
								.collect()
						},
					)?,
					listing: None,
				},
			},
			HomeComponent {
				title: Some("Latest Updates".into()),
				subtitle: Some("Fresh Chapters".into()),
				value: aidoku::HomeComponentValue::MangaChapterList {
					page_size: Some(5),
					entries: parse_response::<ApiResponse<ApiManga>>(latest_res?).map(|json| {
						json.data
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
							.collect()
					})?,
					listing: None,
				},
			},
		];

		Ok(HomeLayout { components })
	}
}
