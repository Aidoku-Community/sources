use super::*;
use aidoku::{ContentRating, MangaStatus, Viewer};
use aidoku_test::aidoku_test;

const MANGA_KEY: &str = "library/manga/9521/dandadan-2";

fn manga(key: &str) -> Manga {
	Manga {
		key: key.into(),
		..Default::default()
	}
}

fn select(id: &str, value: &str) -> FilterValue {
	FilterValue::Select {
		id: id.into(),
		value: value.into(),
	}
}

#[aidoku_test]
fn search_finds_title() {
	let result = ZonaTmo
		.get_search_manga_list(Some("dandadan".into()), 1, Vec::new())
		.unwrap();
	let entry = result.entries.iter().find(|m| m.key == MANGA_KEY).unwrap();
	assert_eq!(entry.title, "Dandadan");
	assert!(entry.cover.is_some());
}

#[aidoku_test]
fn filters_and_pagination() {
	let filters = vec![
		select("type", "manga"),
		select("status", "completed"),
		FilterValue::Sort {
			id: "sort".into(),
			index: 1,
			ascending: true,
		},
	];
	let first = ZonaTmo
		.get_search_manga_list(None, 1, filters.clone())
		.unwrap();
	let second = ZonaTmo.get_search_manga_list(None, 2, filters).unwrap();
	assert!(first.has_next_page);
	assert!(!first.entries.is_empty() && !second.entries.is_empty());
	assert!(first.entries[0].key != second.entries[0].key);
	assert!(
		first
			.entries
			.iter()
			.all(|m| m.key.starts_with("library/manga/"))
	);
}

#[aidoku_test]
fn genres_include_and_exclude() {
	let search = |included: Vec<String>, excluded: Vec<String>| {
		let filter = FilterValue::MultiSelect {
			id: "genders".into(),
			included,
			excluded,
		};
		ZonaTmo
			.get_search_manga_list(None, 1, vec![filter])
			.unwrap()
			.entries
	};
	// 27 is "+18", which Jinx is tagged with
	let is_jinx = |m: &Manga| m.key.starts_with("library/manhwa/178/");
	assert!(search(vec!["27".into()], Vec::new()).iter().any(is_jinx));
	let excluded = search(Vec::new(), vec!["27".into()]);
	assert!(!excluded.is_empty() && !excluded.iter().any(is_jinx));
}

#[aidoku_test]
fn details_and_chapters() {
	let manga = ZonaTmo
		.get_manga_update(manga(MANGA_KEY), true, true)
		.unwrap();
	assert_eq!(manga.title, "Dandadan");
	assert_eq!(manga.authors.unwrap(), ["Yukinobu Tatsu"]);
	assert_eq!(manga.status, MangaStatus::Ongoing);
	assert_eq!(manga.viewer, Viewer::RightToLeft);
	assert_eq!(manga.content_rating, ContentRating::Safe);
	assert!(manga.description.is_some());
	let chapters = manga.chapters.unwrap();
	assert!(chapters.len() > 200);
	assert!(chapters.iter().all(|c| c.chapter_number.is_some()));
	// date_uploaded is not checked: the test runner cannot parse dates without a time
	assert!(chapters.iter().any(|c| c.scanlators.is_some()));
}

#[aidoku_test]
fn mature_webtoon_details() {
	let manga = ZonaTmo
		.get_manga_update(manga("library/manhwa/178/jinx-p1"), true, false)
		.unwrap();
	assert_eq!(manga.viewer, Viewer::Webtoon);
	assert_eq!(manga.content_rating, ContentRating::NSFW);
}

#[aidoku_test]
fn pages_load() {
	let chapter = Chapter {
		key: "1133156".into(),
		..Default::default()
	};
	let pages = ZonaTmo.get_page_list(manga(MANGA_KEY), chapter).unwrap();
	assert!(pages.len() > 10);
	let PageContent::Url(url, _) = &pages[0].content else {
		panic!("expected an image url");
	};
	let request = ZonaTmo.get_image_request(url.clone(), None).unwrap();
	assert!(!request.data().unwrap().is_empty());
}

#[aidoku_test]
fn dynamic_genres() {
	let filters = ZonaTmo.get_dynamic_filters().unwrap();
	assert_eq!(filters.len(), 1);
}

#[aidoku_test]
fn deep_links() {
	assert!(matches!(
		ZonaTmo.handle_deep_link(format!("{BASE_URL}/{MANGA_KEY}")).unwrap(),
		Some(DeepLinkResult::Manga { key }) if key == MANGA_KEY
	));
	assert!(matches!(
		ZonaTmo.handle_deep_link(format!("{BASE_URL}/view_uploads/1133156")).unwrap(),
		Some(DeepLinkResult::Chapter { manga_key, key })
			if manga_key == MANGA_KEY && key == "1133156"
	));
	assert!(ZonaTmo.handle_deep_link(BASE_URL.into()).unwrap().is_none());
}
