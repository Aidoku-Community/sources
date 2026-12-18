use crate::{
	MangaFire,
	helpers::api_get_all,
	models::{ApiManga, ApiResponse},
	settings,
};
use aidoku::{
	Chapter, Home, HomeComponent, HomeLayout, HomePartialResult, Manga, MangaWithChapter, Result,
	alloc::vec, imports::std::send_partial_result,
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

		let [trending, latest] = api_get_all::<ApiResponse<ApiManga>, _>([
			(
				"/titles/top",
				&[
					("type".into(), "trending".into()),
					("days".into(), "1".into()),
					("limit".into(), "30".into()),
				],
			),
			("/titles", &latest_params),
		])?;

		let components = vec![
			HomeComponent {
				title: Some("Trending".into()),
				subtitle: Some("Trending Now".into()),
				value: aidoku::HomeComponentValue::Scroller {
					entries: trending
						.data
						.into_iter()
						.map(Manga::from)
						.map(Into::into)
						.collect(),
					listing: None,
				},
			},
			HomeComponent {
				title: Some("Latest Updates".into()),
				subtitle: Some("Fresh Chapters".into()),
				value: aidoku::HomeComponentValue::MangaChapterList {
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
					listing: None,
				},
			},
		];

		Ok(HomeLayout { components })
	}
}
