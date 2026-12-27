use super::*;
use aidoku::{Manga, alloc::String};
use aidoku_test::aidoku_test;

fn chapter_keys(key: &str) -> Vec<String> {
	GigaViewer::<ShonenJumpPlus>::new()
		.get_manga_update(
			Manga {
				key: key.into(),
				..Default::default()
			},
			true,
			true,
		)
		.expect("failed to fetch series")
		.chapters
		.expect("no chapters")
		.into_iter()
		.map(|chapter| chapter.key)
		.collect()
}

#[aidoku_test]
fn test_paginated_chapters() {
	// the oldest chapter sits past the first page of the api
	let mut keys = chapter_keys("/episode/17106371852950440097");
	let count = keys.len();
	assert!(count > 100, "only {count} chapters");
	assert_eq!(
		keys.last().map(String::as_str),
		Some("/episode/17106371852950440097")
	);
	keys.sort_unstable();
	keys.dedup();
	assert_eq!(keys.len(), count, "chapters are repeated");
}

#[aidoku_test]
fn test_oneshot_chapters() {
	let html = Request::get(format!("{BASE_URL}/series/oneshot"))
		.and_then(|request| request.html())
		.expect("failed to fetch oneshots");
	let url = html
		.select_first(".series-list-item a")
		.and_then(|link| link.attr("href"))
		.expect("no oneshots");
	let key = url.strip_prefix(BASE_URL).expect("unexpected url");
	assert!(!chapter_keys(key).is_empty());
}
