use aidoku::{
	HomeComponent, HomeComponentValue, HomeLayout, Listing, MangaPageResult, Result, alloc::Vec,
	imports::html::Document, prelude::*,
};
use madara::{Params, home};

pub fn parse(
	params: &Params,
	homepage: Result<Document>,
	completed: Result<MangaPageResult>,
) -> Result<HomeLayout> {
	let (mut layout, mut last_error) = match homepage {
		Ok(html) => (home::parse(params, &html), None),
		Err(error) => (HomeLayout::default(), Some(error)),
	};
	let entries: Vec<_> = match completed {
		Ok(result) => result.entries.into_iter().map(Into::into).collect(),
		Err(error) => {
			last_error = Some(error);
			Vec::new()
		}
	};
	if !entries.is_empty() {
		let after_latest = layout
			.components
			.iter()
			.position(|c| matches!(c.value, HomeComponentValue::MangaChapterList { .. }))
			.map_or(layout.components.len(), |index| index + 1);
		layout.components.insert(
			after_latest,
			HomeComponent {
				title: Some("Completed".into()),
				subtitle: None,
				value: HomeComponentValue::Scroller {
					entries,
					listing: Some(Listing {
						id: "completed".into(),
						name: "Completed".into(),
						..Default::default()
					}),
				},
			},
		);
	}
	if layout.components.is_empty() {
		if let Some(error) = last_error {
			return Err(error);
		}
		bail!("The home page had no sections");
	}
	Ok(layout)
}
