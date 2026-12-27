use super::*;
use aidoku::{
	ListingProvider,
	imports::defaults::{DefaultValue, defaults_set},
};
use aidoku_test::aidoku_test;

#[aidoku_test]
fn test_paginated_chapters() {
	// the oldest chapter sits past the first page of the api
	let key = "/episode/4856001361536979282";
	let mut keys = GigaViewer::<ComicDays>::new()
		.get_manga_update(
			Manga {
				key: key.into(),
				..Default::default()
			},
			false,
			true,
		)
		.expect("failed to fetch series")
		.chapters
		.expect("no chapters")
		.into_iter()
		.map(|chapter| chapter.key)
		.collect::<Vec<String>>();
	let count = keys.len();
	assert!(count > 100, "only {count} chapters");
	assert_eq!(keys.last().map(String::as_str), Some(key));
	keys.sort_unstable();
	keys.dedup();
	assert_eq!(keys.len(), count, "chapters are repeated");
}

#[aidoku_test]
fn test_locked_chapters_are_hidden() {
	let locked = || {
		let manga = Manga {
			key: "/episode/4856001361536979282".into(),
			..Default::default()
		};
		GigaViewer::<ComicDays>::new()
			.get_manga_update(manga, false, true)
			.expect("failed to fetch series")
			.chapters
			.expect("no chapters")
			.into_iter()
			.filter(|chapter| chapter.locked)
			.count()
	};
	assert!(locked() > 0, "the series no longer locks chapters");
	defaults_set("showLocked", DefaultValue::Bool(false));
	let hidden = locked();
	defaults_set("showLocked", DefaultValue::Null);
	assert_eq!(hidden, 0);
}

#[aidoku_test]
fn test_listings() {
	let source = GigaViewer::<ComicDays>::new();
	for id in ["series", "oneshot", "newcomer", "daysneo"] {
		let listing = Listing {
			id: id.into(),
			..Default::default()
		};
		let result = source
			.get_manga_list(listing, 1)
			.expect("failed to fetch listing");
		assert!(!result.entries.is_empty(), "{id} is empty");
	}
}
