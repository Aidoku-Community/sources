use crate::{
	Params,
	helpers::{self, ElementImageAttr},
};
use aidoku::{
	Chapter, HomeComponent, HomeComponentValue, HomeLayout, Link, Listing, Manga, MangaWithChapter,
	alloc::{String, Vec},
	imports::html::{Document, Element},
};

pub fn parse(params: &Params, html: &Document) -> HomeLayout {
	let mut components = Vec::new();
	let mut latest: Option<(Option<String>, Vec<MangaWithChapter>)> = None;
	let mut latest_at = 0;
	for block in html
		.select(".widget-manga-popular-slider, .page-listing-item, .widget-manga-recent")
		.into_iter()
		.flatten()
	{
		if block.has_class("page-listing-item") {
			let (_, entries) = latest.get_or_insert_with(|| {
				latest_at = components.len();
				(
					html.select_first(".main-col .c-blog__heading h1, .main-col .entry-title h1")
						.and_then(|el| el.text()),
					Vec::new(),
				)
			});
			entries.extend(
				block
					.select(".page-item-detail")
					.into_iter()
					.flatten()
					.filter_map(|item| {
						chapter_entry(
							params,
							&item,
							".post-title a",
							".item-thumb img",
							".post-on",
						)
					}),
			);
			continue;
		}
		let title = block
			.select_first(".widget-heading .heading, .c-blog__heading h4, .widget-heading")
			.and_then(|el| el.text());
		let slider = block.has_class("widget-manga-popular-slider");
		let (items, link, cover) = if slider {
			(".slider__item", ".post-title a", ".slider__thumb img")
		} else {
			(".popular-item-wrap", ".widget-title a", ".popular-img img")
		};
		let entries: Vec<Link> = block
			.select(items)
			.into_iter()
			.flatten()
			.filter_map(|item| card(params, &item, link, cover))
			.map(Into::into)
			.collect();
		let value = (!entries.is_empty()).then(|| {
			if params.ranked_charts && !slider {
				ranked(entries)
			} else {
				HomeComponentValue::Scroller {
					entries,
					listing: None,
				}
			}
		});
		if let Some(value) = value {
			components.push(HomeComponent {
				title,
				subtitle: None,
				value,
			});
		}
	}
	if let Some((title, entries)) = latest.filter(|(_, entries)| !entries.is_empty()) {
		let title = title.unwrap_or_else(|| "Latest Updates".into());
		components.insert(
			latest_at,
			HomeComponent {
				title: Some(title.clone()),
				subtitle: None,
				value: HomeComponentValue::MangaChapterList {
					page_size: Some(5),
					entries,
					listing: Some(Listing {
						id: "latest".into(),
						name: title,
						..Default::default()
					}),
				},
			},
		);
	}
	HomeLayout { components }
}

pub fn ranked(entries: Vec<Link>) -> HomeComponentValue {
	HomeComponentValue::MangaList {
		ranking: true,
		page_size: Some(3),
		entries,
		listing: None,
	}
}

pub fn card(params: &Params, item: &Element, link: &str, cover: &str) -> Option<Manga> {
	if !helpers::adult_shown(item) {
		return None;
	}
	let link = item.select_first(link)?;
	let title = link.text().filter(|title| !title.is_empty())?;
	let is_novel = helpers::has_novel_badge(item);
	Some(Manga {
		key: link
			.attr("abs:href")?
			.strip_prefix(&*params.base_url)?
			.into(),
		title: helpers::novel_label(title, is_novel),
		cover: item
			.select_first(cover)
			.and_then(|img| img.img_attr(params.use_style_images)),
		..Default::default()
	})
}

pub fn chapter_entry(
	params: &Params,
	item: &Element,
	link: &str,
	cover: &str,
	date: &str,
) -> Option<MangaWithChapter> {
	let manga = card(params, item, link, cover)?;
	let show_locked = crate::settings::show_locked();
	let row = item
		.select(".chapter-item")?
		.find(|row| show_locked || !helpers::chapter_locked(params, row))?;
	let link = row.select_first(".chapter a")?;
	let text = link.text()?;
	let chapter_number = helpers::find_first_f32(&text);
	Some(MangaWithChapter {
		manga,
		chapter: Chapter {
			key: link
				.attr("abs:href")?
				.strip_prefix(&*params.base_url)?
				.into(),
			chapter_number,
			title: helpers::chapter_title(text, chapter_number),
			locked: helpers::chapter_locked(params, &row),
			date_uploaded: row
				.select_first(date)
				.and_then(|el| helpers::element_date(params, &el)),
			..Default::default()
		},
	})
}
