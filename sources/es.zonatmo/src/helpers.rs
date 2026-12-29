use crate::{BASE_URL, REFERER};
use aidoku::{
	Chapter, ContentRating, Manga, MangaStatus, Result, Viewer,
	alloc::{String, Vec, vec},
	imports::{
		html::{Document, Element},
		net::Request,
		std::parse_date,
	},
	prelude::*,
};

pub fn get_html(url: &str) -> Result<Document> {
	Ok(Request::get(url)?.header("Referer", REFERER).html()?)
}

/// Returns the path of a site url, without surrounding slashes, query or fragment.
pub fn path_from_url(url: &str) -> &str {
	let path = url
		.trim_start_matches("https://")
		.trim_start_matches("http://")
		.trim_start_matches("www.")
		.trim_start_matches("zonatmo.org");
	path.split(['?', '#'])
		.next()
		.unwrap_or_default()
		.trim_matches('/')
}

/// Manga keys look like `library/{type}/{id}/{slug}`.
pub fn viewer_from_key(key: &str) -> Viewer {
	match key.split('/').nth(1) {
		Some("manhwa" | "manhua" | "webtoon") => Viewer::Webtoon,
		Some("manga" | "one_shot" | "doujinshi") => Viewer::RightToLeft,
		Some("comic" | "oel") => Viewer::LeftToRight,
		_ => Viewer::Unknown,
	}
}

pub fn rating_from_tags(tags: &[String]) -> ContentRating {
	let has = |names: &[&str]| tags.iter().any(|tag| names.contains(&tag.as_str()));
	if has(&["+18", "+19", "Manhwa +19", "Adulto", "Erotica", "Smut"]) {
		ContentRating::NSFW
	} else if has(&["+15", "Ecchi", "Maduro"]) {
		ContentRating::Suggestive
	} else {
		ContentRating::Safe
	}
}

pub fn parse_status(html: &Document) -> MangaStatus {
	let class = html
		.select_first(".zt-hd__state")
		.and_then(|e| e.attr("class"))
		.unwrap_or_default();
	match class.rsplit("--").next().unwrap_or_default().trim() {
		"publishing" => MangaStatus::Ongoing,
		"ended" => MangaStatus::Completed,
		"hiatus" => MangaStatus::Hiatus,
		"cancelled" => MangaStatus::Cancelled,
		_ => MangaStatus::Unknown,
	}
}

pub fn select_texts(html: &Document, selector: &str) -> Vec<String> {
	html.select(selector)
		.map(|list| list.filter_map(|e| e.text()).collect())
		.unwrap_or_default()
}

pub fn parse_manga_card(card: &Element) -> Option<Manga> {
	let href = card.select_first("a[href*='/library/']")?.attr("href")?;
	let key: String = path_from_url(&href).into();
	Some(Manga {
		title: card.select_first("h4")?.attr("title")?,
		cover: card
			.select_first("img.cover-bg-img")
			.and_then(|img| img.attr("abs:src")),
		url: Some(format!("{BASE_URL}/{key}")),
		key,
		..Default::default()
	})
}

/// A chapter row can contain several uploads, one for each scanlation group.
pub fn parse_chapter_row(row: &Element) -> Vec<Chapter> {
	let chapter_number = row
		.attr("data-chapter-number")
		.and_then(|n| n.trim().parse::<f32>().ok());
	row.select("a[href*='/view_uploads/']")
		.into_iter()
		.flatten()
		.filter_map(|link| {
			let href = link.attr("href")?;
			let key: String = path_from_url(&href).strip_prefix("view_uploads/")?.into();
			let upload = link.parent()?;
			Some(Chapter {
				chapter_number,
				date_uploaded: upload
					.select_first(".text-muted.small")
					.and_then(|e| e.text())
					.and_then(|date| parse_date(date, "dd/MM/yyyy")),
				scanlators: upload
					.select_first("a[href*='/groups/']")
					.and_then(|e| e.text())
					.map(|group| vec![group]),
				url: Some(format!("{BASE_URL}/view_uploads/{key}")),
				key,
				..Default::default()
			})
		})
		.collect()
}
