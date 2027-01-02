use crate::Params;
use aidoku::{
	Chapter, ContentRating, Manga, MangaStatus, Result, Viewer,
	alloc::{String, Vec, vec},
	imports::{
		html::{Document, Element, ElementList},
		net::{Request, Response},
		std::parse_date_with_options,
	},
	prelude::*,
};

pub fn html(url: &str) -> Result<Document> {
	document(Request::get(url)?.send()?)
}

pub fn document(response: Response) -> Result<Document> {
	match response.status_code() {
		200..=299 => Ok(response.get_html()?),
		status => bail!("The site answered {status}"),
	}
}

pub fn manga_key(url: &str) -> Option<String> {
	let (_, path) = url.split_once("/title/")?;
	let key = path.split(['/', '?', '#']).next()?;
	(!key.is_empty()).then(|| key.into())
}

pub fn reader_url(params: &Params, manga_key: &str, chapter_key: &str) -> String {
	if params.series_in_reader {
		format!("{}/read/{manga_key}/{chapter_key}", params.base_url)
	} else {
		format!("{}/read/{chapter_key}", params.base_url)
	}
}

pub fn status(text: &str) -> MangaStatus {
	let text = text.to_ascii_lowercase();
	let has = |words: &[&str]| words.iter().any(|word| text.contains(word));
	if has(&["ongoing"]) {
		MangaStatus::Ongoing
	} else if has(&["complete", "finished"]) {
		MangaStatus::Completed
	} else if has(&["hiatus"]) {
		MangaStatus::Hiatus
	} else if has(&["discontinued", "cancelled"]) {
		MangaStatus::Cancelled
	} else {
		MangaStatus::Unknown
	}
}

pub fn card(item: &Element) -> Option<Manga> {
	Some(Manga {
		key: manga_key(&item.select_first("a[href*='/title/']")?.attr("href")?)?,
		title: item.select_first("h2, h3")?.text()?,
		cover: item.select_first("img").and_then(|img| img.attr("abs:src")),
		status: item
			.select_first(".cover-label, .cover-status, .eyebrow, .tag--done")
			.and_then(|badge| badge.text())
			.map(|badge| status(&badge))
			.unwrap_or_default(),
		..Default::default()
	})
}

pub fn cards(items: Option<ElementList>) -> Vec<Manga> {
	items
		.into_iter()
		.flatten()
		.filter_map(|item| card(&item))
		.collect()
}

fn credits(info: &Element) -> Option<String> {
	if let Some(credit) = info.select_first(".book__credit") {
		// `Ongoing · 18+ · By Naruki · 2021`
		let credit = credit.text()?;
		return credit
			.split(" · ")
			.find_map(|part| part.strip_prefix("By "))
			.map(Into::into);
	}
	// `Naruki · 2021`
	let credit = info.select_first("h1 + p.muted, p > strong")?.text()?;
	credit
		.split(" · ")
		.next()
		.filter(|names| *names != "Author not listed")
		.map(Into::into)
}

pub fn details(html: &Document, manga: &mut Manga) -> Result<()> {
	let info = html
		.select_first("section.detail, .cherri-detail, .book__in")
		.ok_or(error!("Series details not found"))?;
	manga.title = info
		.select_first("h1")
		.and_then(|title| title.text())
		.ok_or(error!("Series title not found"))?;
	manga.cover = info.select_first("img").and_then(|img| img.attr("abs:src"));
	manga.description = html
		.select_first("p.synopsis, .cherri-detail__description, .synopsis .clamp")
		.and_then(|synopsis| synopsis.text())
		.filter(|synopsis| synopsis != "-");

	let credits = credits(&info).unwrap_or_default();
	let (artists, authors): (Vec<_>, Vec<_>) = credits
		.split(',')
		.map(str::trim)
		.filter(|name| !name.is_empty())
		.partition(|name| name.starts_with("Art: "));
	manga.authors = Some(authors.into_iter().map(Into::into).collect());
	manga.artists = Some(
		artists
			.into_iter()
			.map(|name| name.trim_start_matches("Art: ").into())
			.collect(),
	);

	let badge = info
		.select_first(".eyebrow, .book__credit")
		.and_then(|badge| badge.text())
		.unwrap_or_default();
	manga.status = status(&badge);

	let mut tags: Vec<String> = info
		.select(".tags a, .cherri-detail__chips a, .chips a")
		.into_iter()
		.flatten()
		.filter_map(|tag| tag.text())
		.collect();
	tags.sort_unstable();
	tags.dedup();
	let tagged = |names: &[&str]| tags.iter().any(|tag| names.contains(&tag.as_str()));
	manga.content_rating = if badge.contains("18+") {
		ContentRating::NSFW
	} else if tagged(&["Ecchi"]) {
		ContentRating::Suggestive
	} else {
		ContentRating::Unknown
	};
	manga.viewer = if tagged(&["Manhwa", "Manhua", "Manhwa/Manhua"]) {
		Viewer::Webtoon
	} else {
		Viewer::RightToLeft
	};
	manga.tags = Some(tags);
	Ok(())
}

// `Chapter 117 END`, `Ch. 30`, `Volume 3`, `Chapter Oneshot`
pub fn named_chapter(name: &str) -> Chapter {
	let (kind, label) = name.split_once(' ').unwrap_or_default();
	let (number, note) = label.split_once(' ').unwrap_or((label, ""));
	let Ok(number) = number.parse::<f32>() else {
		return Chapter {
			title: Some(name.into()),
			..Default::default()
		};
	};
	let volume = kind == "Volume";
	Chapter {
		title: (!note.is_empty() && note != "RAW").then(|| note.into()),
		chapter_number: (!volume).then_some(number),
		volume_number: volume.then_some(number),
		scanlators: (note == "RAW").then(|| vec![note.into()]),
		..Default::default()
	}
}

pub fn chapter(link: &Element, name: &str, time: Option<Element>) -> Option<Chapter> {
	Some(Chapter {
		key: link.attr("href")?.rsplit('/').next()?.into(),
		date_uploaded: time
			.and_then(|time| time.attr("datetime"))
			.and_then(|date| {
				parse_date_with_options(date, "yyyy-MM-dd'T'HH:mm:ssXXX", "en_US_POSIX", "UTC")
			}),
		..named_chapter(name)
	})
}

pub fn chapters(html: &Document) -> Vec<Chapter> {
	html.select("a[data-chapter-group], a[data-chapter-row], [data-chapter-row] a")
		.into_iter()
		.flatten()
		.filter_map(|row| {
			let name = row.select_first("strong, .chapterlist__name")?.own_text()?;
			let mut chapter = chapter(&row, &name, row.select_first("time"))?;
			if chapter.date_uploaded.is_none() {
				// `56 views · Oct 31, 2026 ↗`
				chapter.date_uploaded = row
					.select_first("strong + span")
					.and_then(|line| line.own_text())
					.and_then(|line| {
						let (_, date) = line.split_once(" · ")?;
						parse_date_with_options(date, "MMM d, yyyy", "en_US_POSIX", "UTC")
					});
			}
			chapter.url = row.attr("abs:href");
			Some(chapter)
		})
		.collect()
}
