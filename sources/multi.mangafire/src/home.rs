use crate::{
	MangaFire,
	helpers::api_get_all,
	models::{ApiManga, ApiResponse},
	settings,
};
use aidoku::{
	Chapter, Home, HomeComponent, HomeLayout, HomePartialResult, Manga, MangaWithChapter, Result,
	alloc::{Vec, borrow::Cow, vec},
	imports::std::send_partial_result,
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

		let ratings: Vec<(Cow<'_, str>, Cow<'_, str>)> = settings::get_content_ratings()?
			.into_iter()
			.map(|rating| ("content_ratings[]".into(), rating.into()))
			.collect();

		let mut trending_params = vec![
			("type".into(), "trending".into()),
			("days".into(), "1".into()),
			("limit".into(), "30".into()),
		];
		trending_params.extend(ratings.iter().cloned());

		let mut latest_params = vec![
			("order[chapter_updated_at]".into(), "desc".into()),
			("hot".into(), "1".into()),
			("page".into(), "1".into()),
			("limit".into(), "30".into()),
		];
		for lang in settings::get_languages()? {
			latest_params.push(("languages[]".into(), lang.into()));
		}
		latest_params.extend(ratings);

		let [trending, latest] = api_get_all::<ApiResponse<ApiManga>, _>([
			("/titles/top", &trending_params),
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
