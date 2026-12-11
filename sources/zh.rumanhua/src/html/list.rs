use crate::net::{manga_url, parse_path};
use aidoku::{
	Manga, MangaPageResult,
	alloc::{String, Vec},
	imports::html::{Document, Element},
};

fn cover(img: Option<Element>) -> Option<String> {
	let img = img?;
	img.attr("data-src")
		.filter(|s| !s.is_empty())
		.or_else(|| img.attr("src"))
		.filter(|s| !s.is_empty() && !s.contains("/static/images/"))
}

fn text(el: Option<Element>) -> Option<String> {
	el.and_then(|e| e.text()).filter(|t| !t.is_empty())
}

fn push_unique(entries: &mut Vec<Manga>, manga: Manga) {
	if !entries.iter().any(|m| m.key == manga.key) {
		entries.push(manga);
	}
}

/// /rank/{1-6} and /sort/{1-16}, every entry is on one page
pub fn parse_listing(html: &Document) -> MangaPageResult {
	let mut entries = Vec::new();
	for item in html.select(".wholike .likedata").into_iter().flatten() {
		let Some((key, None)) = item
			.select_first("a")
			.and_then(|a| a.attr("href"))
			.and_then(|href| parse_path(&href))
		else {
			continue;
		};
		let img = item.select_first(".likeimg img");
		let title = text(item.select_first(".le-t"))
			.or_else(|| img.as_ref().and_then(|i| i.attr("title")))
			.unwrap_or_default();
		push_unique(
			&mut entries,
			Manga {
				url: Some(manga_url(&key)),
				key,
				title,
				cover: cover(img),
				..Default::default()
			},
		);
	}
	MangaPageResult {
		entries,
		has_next_page: false,
	}
}

pub fn parse_search(html: &Document) -> MangaPageResult {
	let mut entries = Vec::new();
	for item in html.select(".s-data .col-auto").into_iter().flatten() {
		let Some((key, None)) = item
			.select_first("a")
			.and_then(|a| a.attr("href"))
			.and_then(|href| parse_path(&href))
		else {
			continue;
		};
		let img = item.select_first("img");
		let title = text(item.select_first(".e-title"))
			.or_else(|| img.as_ref().and_then(|i| i.attr("title")))
			.unwrap_or_default();
		push_unique(
			&mut entries,
			Manga {
				url: Some(manga_url(&key)),
				key,
				title,
				cover: cover(img),
				..Default::default()
			},
		);
	}
	MangaPageResult {
		entries,
		has_next_page: false,
	}
}
