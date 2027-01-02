use crate::{
	BASE_URL, Bunkobon,
	helpers::{catalog_query, cover_url, display_title},
	models::{BatchResponse, CatalogResponse},
	settings,
};
use aidoku::{
	Home, HomeComponent, HomeComponentValue, HomeLayout, Link, Listing, Manga, Result,
	alloc::{Vec, string::ToString, vec},
	helpers::uri::QueryParameters,
	imports::net::{Request, RequestError, Response},
	prelude::*,
};
use serde_json::json;

const ROW_SIZE: usize = 20;
// Written into the site's own page, and in no request
const CLASSICS: [&str; 8] = ["413", "1014", "677", "1234", "490", "2276", "390", "692"];

fn trending(
	response: core::result::Result<Response, RequestError>,
	label_editions: bool,
) -> Result<Vec<Link>> {
	let response: CatalogResponse = response?.get_json_owned()?;
	Ok(response
		.items
		.into_iter()
		.take(ROW_SIZE)
		.map(|item| item.into_manga(label_editions).into())
		.collect())
}

fn classics(
	response: core::result::Result<Response, RequestError>,
	category: &str,
	label_editions: bool,
) -> Result<Vec<Link>> {
	let mut response: BatchResponse = response?.get_json_owned()?;
	Ok(CLASSICS
		.iter()
		.filter_map(|id| {
			let series = response.series.remove(&format!("{category}:{id}"))??;
			Some(
				Manga {
					key: format!("{id}/{category}"),
					title: display_title(&series.title, category, label_editions),
					cover: Some(cover_url(id, category)),
					..Default::default()
				}
				.into(),
			)
		})
		.collect())
}

impl Home for Bunkobon {
	fn get_home(&self) -> Result<HomeLayout> {
		let categories = settings::categories();
		let Some(category) = categories.first() else {
			return Ok(HomeLayout::default());
		};
		let label_editions = settings::label_editions();
		let mut qs = QueryParameters::new();
		catalog_query(&mut qs, "trending", &categories, settings::show_mature());
		let batch = json!({
			"series": CLASSICS.map(|id| json!({ "id": id, "lang": category })),
		});
		let mut responses = Request::send_all([
			Request::get(format!("{BASE_URL}/api/catalog?{qs}"))?,
			Request::post(format!("{BASE_URL}/api/catalog/metadata-batch"))?
				.header("Content-Type", "application/json")
				.body(batch.to_string()),
		])
		.into_iter();
		let (Some(trending_response), Some(classics_response)) =
			(responses.next(), responses.next())
		else {
			bail!("Bunkobon didn't answer");
		};

		let sections = vec![
			(
				"Trending",
				trending(trending_response, label_editions),
				Some(Listing {
					id: "trending".into(),
					name: "Trending".into(),
					..Default::default()
				}),
			),
			(
				"All-Time Classics",
				classics(classics_response, category, label_editions),
				None,
			),
		];
		let mut components = Vec::new();
		let mut error = None;
		for (title, entries, listing) in sections {
			match entries {
				Ok(entries) if !entries.is_empty() => components.push(HomeComponent {
					title: Some(title.into()),
					subtitle: None,
					value: HomeComponentValue::Scroller { entries, listing },
				}),
				Ok(_) => {}
				Err(failure) => error = Some(failure),
			}
		}
		match error {
			Some(error) if components.is_empty() => Err(error),
			_ => Ok(HomeLayout { components }),
		}
	}
}
