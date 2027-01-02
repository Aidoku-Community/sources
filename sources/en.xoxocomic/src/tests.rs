use crate::helpers::{Wanted, chapter_key, deep_link, issue_number, manga_key, split_authors};
use aidoku::{DeepLinkResult, FilterValue, alloc::vec};
use aidoku_test::aidoku_test;

#[aidoku_test]
fn keys_from_urls() {
	let url = "https://xoxocomic.com/comic/some-series/issue-1/123?x=1";
	assert_eq!(manga_key(url), "some-series");
	assert_eq!(chapter_key(url).as_deref(), Some("issue-1/123"));
	assert_eq!(chapter_key("https://xoxocomic.com/comic/some-series"), None);
	assert_eq!(manga_key("https://xoxocomic.com/hot-comic"), "");
}

#[aidoku_test]
fn deep_links() {
	assert_eq!(
		deep_link("https://xoxocomic.com/comic/spawn"),
		Some(DeepLinkResult::Manga {
			key: "spawn".into()
		})
	);
	assert_eq!(
		deep_link("https://xoxocomic.com/comic/spawn/issue-2/all"),
		Some(DeepLinkResult::Chapter {
			manga_key: "spawn".into(),
			key: "issue-2".into()
		})
	);
	assert_eq!(deep_link("https://xoxocomic.com/hot-comic"), None);
}

#[aidoku_test]
fn numbers_only_regular_issues() {
	assert_eq!(issue_number("Issue #1.5"), Some(1.5));
	assert_eq!(issue_number("Annual #1"), None);
	assert_eq!(issue_number("TPB"), None);
}

#[aidoku_test]
fn authors_are_split() {
	assert_eq!(
		split_authors(vec!["Erik Larsen\n   - Todd McFarlane".into()]),
		["Erik Larsen", "Todd McFarlane"]
	);
	assert!(split_authors(vec!["Updating".into()]).is_empty());
}

#[aidoku_test]
fn filters_match_entry_details() {
	let filters = [
		FilterValue::Select {
			id: "genre".into(),
			value: "movies-tv-comic".into(),
		},
		FilterValue::Select {
			id: "status".into(),
			value: "2".into(),
		},
	];
	let details = vec![
		"Genres: Horror, Movies & TV".into(),
		"Status: Completed".into(),
	];
	assert!(Wanted::new(true, &filters).matches(&details));
	assert!(!Wanted::new(true, &filters).matches(&["Status: Ongoing".into()]));
	assert!(!Wanted::new(true, &filters).matches(&[]));
}
