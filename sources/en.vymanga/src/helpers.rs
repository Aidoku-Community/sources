use crate::settings;
use aidoku::{
	Chapter, ContentRating, Manga, MangaPageResult, MangaStatus, Result, Viewer,
	alloc::{String, Vec, format, string::ToString, vec},
	helpers::uri::QueryParameters,
	imports::{
		html::{Document, Element},
		net::{Request, Response},
		std::{current_date, parse_date_with_options},
	},
	prelude::*,
};

pub const SORTS: [&str; 4] = ["viewed", "scored", "created_at", "updated_at"];

pub fn manga_url(key: &str) -> String {
	format!("{}/manga/{key}", settings::base_url())
}

pub fn manga_key(url: &str) -> Option<String> {
	url.split_once("/manga/")?
		.1
		.split(['/', '?', '#'])
		.next()
		.filter(|key| !key.is_empty())
		.map(Into::into)
}

/// Finishes a search with its page and genres. The genres excluded in settings apply
/// unless the search includes them.
pub fn search_url(
	mut qs: QueryParameters,
	page: i32,
	included: &[String],
	excluded: &[String],
) -> String {
	qs.push_encoded("page", Some(&page.to_string()));
	for genre in included {
		qs.push("genre[]", Some(genre));
	}
	for genre in settings::excluded_genres().iter().chain(excluded) {
		if !included.contains(genre) {
			qs.push("exclude_genre[]", Some(genre));
		}
	}
	format!("{}/search?{qs}", settings::base_url())
}

pub fn sorted_url(sort: &str, page: i32) -> String {
	let mut qs = QueryParameters::new();
	qs.push_encoded("sort", Some(sort));
	search_url(qs, page, &[], &[])
}

pub fn parse_html(response: &Response) -> Result<Document> {
	let status = response.status_code();
	if status != 200 {
		bail!("VyManga answered with HTTP {status}");
	}
	Ok(response.get_html()?)
}

pub fn get_html(url: &str) -> Result<Document> {
	parse_html(&Request::get(url)?.send()?)
}

fn image(img: &Element) -> Option<String> {
	img.attr("data-src").or_else(|| img.attr("src"))
}

fn text(element: Option<Element>) -> Option<String> {
	element?.text().filter(|text| !text.is_empty())
}

pub fn parse_page(html: &Document) -> MangaPageResult {
	MangaPageResult {
		entries: html
			.select(".comic-card > a")
			.map(|cards| {
				cards
					.filter_map(|card| {
						Some(Manga {
							key: manga_key(&card.attr("href")?)?,
							title: text(card.select_first("h3"))?,
							cover: card.select_first("img").and_then(|img| image(&img)),
							content_rating: if card.select_first(".cover-adult").is_some() {
								ContentRating::NSFW
							} else {
								ContentRating::Unknown
							},
							..Default::default()
						})
					})
					.collect()
			})
			.unwrap_or_default(),
		has_next_page: html.select_first("[rel=next]").is_some(),
	}
}

fn credits(names: impl Iterator<Item = String>) -> Option<Vec<String>> {
	let mut credits: Vec<String> = Vec::new();
	for name in names {
		// The site prints "--" where a series has no credits
		if !name.is_empty() && name != "--" && !credits.contains(&name) {
			credits.push(name);
		}
	}
	(!credits.is_empty()).then_some(credits)
}

fn genres(names: impl Iterator<Item = String>) -> Option<Vec<String>> {
	let mut genres: Vec<String> = names.collect();
	genres.sort_unstable();
	genres.dedup();
	(!genres.is_empty()).then_some(genres)
}

fn status(text: Option<String>) -> Option<MangaStatus> {
	match text?.to_lowercase().as_str() {
		"ongoing" => Some(MangaStatus::Ongoing),
		"completed" => Some(MangaStatus::Completed),
		_ => None,
	}
}

fn classify(manga: &mut Manga) {
	let tags = manga.tags.as_deref().unwrap_or_default();
	let tagged = |names: &[&str]| {
		tags.iter()
			.any(|tag| names.iter().any(|name| tag.eq_ignore_ascii_case(name)))
	};
	manga.content_rating = if tagged(&["Erotica", "Pornographic", "R-18", "Smut"]) {
		ContentRating::NSFW
	} else if tagged(&["Ecchi", "Mature"]) {
		ContentRating::Suggestive
	} else {
		ContentRating::Safe
	};
	manga.viewer = if tagged(&["Long strip", "Manhua", "Manhwa", "Webtoons"]) {
		Viewer::Webtoon
	} else if tagged(&["Manga"]) {
		Viewer::RightToLeft
	} else {
		Viewer::Unknown
	};
}

pub fn parse_manga(key: String, info: &Element) -> Result<Manga> {
	let mut manga = Manga {
		url: Some(manga_url(&key)),
		key,
		title: text(info.select_first("h1")).ok_or_else(|| error!("Missing title"))?,
		cover: info
			.select_first("img.manga-cover-main")
			.and_then(|cover| cover.attr("src")),
		description: text(info.select_first(".summary > .content")),
		status: info
			.select(".v2-hero-head span span")
			.and_then(|mut badges| badges.find_map(|badge| status(badge.text())))
			.unwrap_or_default(),
		..Default::default()
	};
	if let (Some(labels), Some(rows)) = (info.select("dt"), info.select("dd")) {
		for (label, row) in labels.zip(rows) {
			let Some(links) = row.select("a") else {
				continue;
			};
			let links = links.filter_map(|link| link.text());
			match label.text().as_deref() {
				Some("Authors") => manga.authors = credits(links),
				Some("Artists") => manga.artists = credits(links),
				Some("Genres") => manga.tags = genres(links),
				_ => {}
			}
		}
	}
	classify(&mut manga);
	Ok(manga)
}

pub fn parse_slide(slide: &Element) -> Option<Manga> {
	let link = slide.select_first("a")?;
	let key = manga_key(&link.attr("href")?)?;
	let mut manga = Manga {
		url: Some(manga_url(&key)),
		key,
		title: text(slide.select_first("p > a"))?,
		cover: link.select_first("img").and_then(|img| image(&img)),
		description: text(slide.select_first(".v2-desc")),
		tags: slide
			.select("ul + div > span")
			.and_then(|tags| genres(tags.filter_map(|tag| tag.text()))),
		..Default::default()
	};
	classify(&mut manga);
	let mut pills = Vec::new();
	for stat in slide.select("li").into_iter().flatten() {
		if stat.select_first(".fa-star").is_some() {
			let rating = stat.text().unwrap_or_default();
			if let Some((score, votes)) = rating.split_once("/10")
				&& votes.trim_matches([' ', '(', ')']) != "0"
			{
				pills.push(format!("★ {score}"));
			}
		} else if stat.select_first(".fa-eye").is_some() {
			pills.extend(stat.text().map(|views| format!("{views} views")));
		} else if stat.select_first(".fa-user-edit").is_some() {
			manga.authors = stat
				.untrimmed_text()
				.and_then(|authors| credits(authors.split(",  ").map(|name| name.trim().into())));
		} else if let Some(status) = status(stat.text()) {
			manga.status = status;
		}
	}
	pills.extend(manga.tags.take().into_iter().flatten());
	manga.tags = (!pills.is_empty()).then_some(pills);
	Some(manga)
}

fn take_number(text: &mut &str, label: &str) -> Option<f32> {
	let rest = text.strip_prefix(label)?;
	let end = rest
		.find(|c: char| !c.is_ascii_digit() && c != '.')
		.unwrap_or(rest.len());
	let number = rest[..end].parse().ok()?;
	*text = rest[end..].trim_start_matches([' ', ':']);
	Some(number)
}

fn parse_chapter_date(text: &str) -> Option<i64> {
	let Some(elapsed) = text.strip_suffix(" ago") else {
		return parse_date_with_options(text, "MMM dd, yyyy", "en_US_POSIX", "UTC");
	};
	let (amount, unit) = elapsed.split_once(' ')?;
	let seconds = match unit.trim_end_matches('s') {
		"second" => 1,
		"minute" => 60,
		"hour" => 3600,
		"day" => 86400,
		_ => return None,
	};
	Some(current_date() - amount.parse::<i64>().ok()? * seconds)
}

pub fn parse_chapters(html: &Document) -> Vec<Chapter> {
	let links: Vec<(String, Element)> = html
		.select(".list-chapter")
		.map(|links| {
			links
				.filter_map(|link| {
					let name = text(link.select_first(".v2-ch-name"))?;
					let name = match text(link.select_first(".v2-ch-vol")) {
						Some(volume) => format!("{volume} {name}"),
						None => name,
					};
					Some((name, link))
				})
				.collect()
		})
		.unwrap_or_default();
	links
		.iter()
		.enumerate()
		.map(|(index, (name, link))| {
			// Chapter ids repeat ("chapter-0", "chapter-false") and each link is encrypted
			// anew on every load, so the name is the key, counted from the oldest when a
			// name repeats.
			let repeats = links[index + 1..]
				.iter()
				.filter(|(other, _)| other == name)
				.count();
			let mut title = name.as_str();
			let volume_number = take_number(&mut title, "Vol.");
			let chapter_number = take_number(&mut title, "Chapter ");
			Chapter {
				key: if repeats == 0 {
					name.clone()
				} else {
					format!("{name}#{}", repeats + 1)
				},
				title: (!title.is_empty()).then(|| title.into()),
				scanlators: link.attr("title").and_then(|title| {
					Some(vec![title.strip_prefix("Uploaded by ")?.trim().into()])
				}),
				chapter_number,
				volume_number,
				date_uploaded: text(link.select_first(".v2-ch-date"))
					.and_then(|date| parse_chapter_date(&date)),
				url: link.attr("href"),
				..Default::default()
			}
		})
		.collect()
}
