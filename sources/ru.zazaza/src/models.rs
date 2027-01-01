use aidoku::{
	Manga, MangaPageResult,
	alloc::{String, Vec},
};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct SearchResponse {
	total: i32,
	limit: i32,
	offset: i32,
	list: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
	element_id: ElementId,
	name: String,
	pic_url: Option<String>,
	for_sale: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ElementId {
	link_name: String,
}

#[derive(Deserialize)]
pub struct PersonResponse {
	pub results: Option<Vec<Person>>,
}

#[derive(Deserialize)]
pub struct Person {
	pub id: String,
}

impl From<SearchResponse> for MangaPageResult {
	fn from(response: SearchResponse) -> Self {
		MangaPageResult {
			has_next_page: response.offset + response.limit < response.total,
			entries: response
				.list
				.into_iter()
				// licensed series redirect to a different site
				.filter(|entry| !entry.for_sale)
				.map(|entry| Manga {
					key: entry.element_id.link_name,
					title: entry.name,
					cover: entry.pic_url,
					..Default::default()
				})
				.collect(),
		}
	}
}
