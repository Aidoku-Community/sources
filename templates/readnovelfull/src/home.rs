use crate::{
	Params, Theme,
	helpers::{chapter, cover, fallback_cover, novel_key, styled_cards},
};
use aidoku::{
	Chapter, HomeComponent, HomeComponentValue, Listing, Manga, MangaWithChapter,
	alloc::{String, Vec},
	imports::html::{Document, Element},
};

fn listing(params: &Params, link: Option<Element>, name: &str) -> Option<Listing> {
	let url = link?.attr("abs:href")?;
	let id = url.strip_prefix(&*params.base_url)?.trim_start_matches('/');
	Some(Listing {
		id: id.into(),
		name: name.into(),
		..Default::default()
	})
}

fn scroller(title: Option<String>, entries: Vec<Manga>, listing: Option<Listing>) -> HomeComponent {
	HomeComponent {
		title,
		value: HomeComponentValue::Scroller {
			entries: entries.into_iter().map(Into::into).collect(),
			listing,
		},
		..Default::default()
	}
}

fn release(params: &Params, item: Element) -> Option<MangaWithChapter> {
	let link = item.select_first("a.home-release-title")?;
	let chapter_link = item.select_first(".home-release-chapter a")?;
	let name = chapter_link
		.select_first(".chapter-full")
		.and_then(|name| name.text())?;
	Some(MangaWithChapter {
		manga: Manga {
			key: novel_key(params, &link.attr("abs:href")?)?,
			title: link.text()?,
			cover: item
				.select_first(".home-release-pic img")
				.and_then(|img| img.attr("abs:src"))
				.map(cover),
			..Default::default()
		},
		chapter: Chapter {
			url: None,
			..chapter(params, &chapter_link.attr("abs:href")?, &name)?
		},
	})
}

fn styled(params: &Params, html: &Document) -> Vec<HomeComponent> {
	let mut components = Vec::new();
	let hot = styled_cards(params, html.select(".home-recommendations div.li"));
	if !hot.is_empty() {
		components.push(scroller(None, hot, None));
	}
	for heading in html.select("div.g-tit").into_iter().flatten() {
		let (Some(title), Some(section)) = (
			heading.select_first("h3").and_then(|h3| h3.text()),
			heading.parent(),
		) else {
			continue;
		};
		let listing = listing(params, heading.select_first("a.more"), &title);
		let releases: Vec<_> = section
			.select("ul.home-release-list li")
			.into_iter()
			.flatten()
			.filter_map(|item| release(params, item))
			.collect();
		if !releases.is_empty() {
			components.push(HomeComponent {
				title: Some(title),
				value: HomeComponentValue::MangaChapterList {
					page_size: Some(5),
					entries: releases,
					listing,
				},
				..Default::default()
			});
			continue;
		}
		let shelf = styled_cards(params, section.select(".home-shelf-grid div.li"));
		if !shelf.is_empty() {
			components.push(scroller(Some(title), shelf, listing));
		}
	}
	components
}

fn original(params: &Params, html: &Document) -> Vec<HomeComponent> {
	let mut components = Vec::new();
	for header in html.select("div.header-list").into_iter().flatten() {
		let (Some(link), Some(section)) = (header.select_first("h2 a"), header.parent()) else {
			continue;
		};
		let Some(title) = link.text() else {
			continue;
		};
		let entries: Vec<_> = section
			.select("a[href][title]")
			.into_iter()
			.flatten()
			.filter_map(|card| {
				let key = novel_key(params, &card.attr("abs:href")?)?;
				Some(Manga {
					cover: card
						.select_first("img")
						.and_then(|img| img.attr("abs:src"))
						.or_else(|| fallback_cover(params, &key)),
					key,
					title: card.attr("title")?,
					..Default::default()
				})
			})
			.collect();
		if !entries.is_empty() {
			let listing = listing(params, Some(link), &title);
			components.push(scroller(Some(title), entries, listing));
		}
	}
	components
}

pub fn parse(params: &Params, html: &Document) -> Vec<HomeComponent> {
	match params.theme {
		Theme::FreeWebNovel => styled(params, html),
		Theme::ReadNovelFull => original(params, html),
	}
}
