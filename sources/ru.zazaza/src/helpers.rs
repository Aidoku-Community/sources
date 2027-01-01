use crate::{
	BASE_URL,
	models::{PersonResponse, SearchResponse},
};
use aidoku::{
	Chapter, ContentRating, Manga, MangaPageResult, MangaStatus, Page, PageContent, Result, Viewer,
	alloc::{String, Vec, string::ToString},
	helpers::{element::ElementHelpers, uri::QueryParameters},
	imports::{
		html::{Document, Element},
		net::Request,
		std::parse_date_with_options,
	},
	prelude::*,
};

const PAGE_SIZE: i32 = 50;

pub fn search(mut qs: QueryParameters, page: i32) -> Result<MangaPageResult> {
	qs.push("offset", Some(&((page - 1) * PAGE_SIZE).to_string()));
	Ok(Request::get(format!("{BASE_URL}/api/catalog/search?{qs}"))?
		.json_owned::<SearchResponse>()?
		.into())
}

pub fn find_person_id(name: &str) -> Result<Option<String>> {
	let mut qs = QueryParameters::new();
	qs.push("q", Some(name));
	Ok(Request::get(format!("{BASE_URL}/search/persons?{qs}"))?
		.json_owned::<PersonResponse>()?
		.results
		.and_then(|results| results.into_iter().next())
		.map(|person| person.id))
}

pub fn parse_details(html: &Document, manga: &mut Manga) {
	if let Some(title) = html
		.select_first("h1.cr-hero-names__main")
		.and_then(|el| el.text())
	{
		manga.title = title;
	}
	manga.cover = html
		.select_first("img.cr-hero-poster__img[src]")
		.and_then(|img| img.attr("abs:src"));
	manga.description = html
		.select_first("div[itemprop=description]")
		.and_then(|el| el.text_with_newlines())
		.map(|text| text.trim().into());
	manga.authors = parse_persons(html, &["Автор", "Сценарист"]);
	manga.artists = parse_persons(html, &["Художник"]);

	manga.tags = html
		.select_first(".creation-element-tags")
		.and_then(|el| el.select("a[href*='/list/genre/'] span"))
		.map(|els| els.filter_map(|el| el.text()).collect());

	let has_tag = |name: &str| manga.tags.iter().flatten().any(|tag| tag == name);
	let has_limitation = |name: &str| {
		html.select_first(format!("a[href='/list/limitation/{name}']"))
			.is_some()
	};
	manga.content_rating = if has_limitation("nc_17") || has_tag("Эротика") {
		ContentRating::NSFW
	} else if has_limitation("r") || has_tag("Этти") || html.select_first(".mtr-message").is_some()
	{
		ContentRating::Suggestive
	} else {
		ContentRating::Safe
	};
	manga.viewer = match html
		.select_first(".cr-hero-short-details a[href*='/list/category/']")
		.and_then(|el| el.attr("href"))
		.as_deref()
	{
		Some("/list/category/manga" | "/list/category/doujinshi" | "/list/category/yonkoma") => {
			Viewer::RightToLeft
		}
		Some("/list/category/manhwa" | "/list/category/manhua") => Viewer::Webtoon,
		Some("/list/category/comix" | "/list/category/amerimanga") => Viewer::LeftToRight,
		_ => Viewer::Unknown,
	};
	manga.status = match html
		.select_first("[data-production-status]")
		.and_then(|el| el.attr("data-production-status"))
		.as_deref()
	{
		Some("PROGRESS") => MangaStatus::Ongoing,
		Some("FINISHED") => MangaStatus::Completed,
		Some("POSTPONED") => MangaStatus::Hiatus,
		Some("CANCELED") => MangaStatus::Cancelled,
		_ => MangaStatus::Unknown,
	};
	manga.url = Some(format!("{BASE_URL}/{}", manga.key));
}

fn parse_persons(html: &Document, roles: &[&str]) -> Option<Vec<String>> {
	let mut names = Vec::new();
	for item in html
		.select_first(".cr-main-persons")?
		.select(".cr-main-person-item")?
	{
		// roles are plural when there are several people
		if let Some(role) = item
			.select_first(".cr-main-person-item__role")
			.and_then(|el| el.text())
			&& roles.iter().any(|name| role.starts_with(name))
			&& let Some(links) = item.select(".cr-main-person-item__name a")
		{
			names.extend(links.filter_map(|el| el.text()));
		}
	}
	(!names.is_empty()).then_some(names)
}

pub fn parse_chapters(html: &Document) -> Option<Vec<Chapter>> {
	html.select("#chapters-list tr.item-row")
		.map(|rows| rows.filter_map(|row| parse_chapter(&row)).collect())
}

fn parse_chapter(row: &Element) -> Option<Chapter> {
	let link = row.select_first("a.chapter-link")?;
	let url = link.attr("abs:href")?;
	let (rest, number) = url.rsplit_once('/')?;
	let volume = rest.rsplit_once("/vol")?.1;

	let text = link.own_text()?;
	let text = text.trim();
	// the number of a bonus chapter is internal
	let bonus = text
		.strip_prefix(volume)
		.map(|text| text.trim())
		.filter(|text| text.starts_with("Экстра"));
	let title = bonus.unwrap_or_else(|| {
		text.trim_start_matches(&format!("{volume} - {number}"))
			.trim()
	});

	Some(Chapter {
		key: format!("vol{volume}/{number}"),
		title: (!title.is_empty()).then(|| title.into()),
		chapter_number: if bonus.is_none() {
			number.parse().ok()
		} else {
			None
		},
		volume_number: volume.parse().ok(),
		date_uploaded: row
			.select_first("[data-date-raw]")
			.and_then(|el| el.attr("data-date-raw"))
			.and_then(|date| {
				parse_date_with_options(
					date.split('.').next()?,
					"yyyy-MM-dd HH:mm:ss",
					"en_US_POSIX",
					"UTC",
				)
			}),
		scanlators: link
			.attr("title")
			.filter(|title| !title.is_empty())
			.map(|title| {
				title
					.split(", ")
					.map(|name| name.trim_end_matches(" Переводчик").into())
					.collect()
			}),
		url: Some(url),
		..Default::default()
	})
}

// ['https://host/','',"path.png?t=1",800,1200, '']
pub fn parse_pages(html: &str) -> Option<Vec<Page>> {
	let (_, list) = html.split_once("readerInit(chapterInfo, [[")?;
	let (list, _) = list.split_once("]]")?;
	Some(
		list.split("],[")
			.filter_map(|item| {
				let mut strings = item.split(['\'', '"']).skip(1).step_by(2);
				let host = strings.next()?;
				let path = strings.nth(1)?;
				// placeholders for removed chapters
				if path.starts_with("/static/deleted") {
					return None;
				}
				let path = path.split('?').next()?;
				Some(Page {
					content: PageContent::url(format!("{host}{path}")),
					..Default::default()
				})
			})
			.collect(),
	)
}
