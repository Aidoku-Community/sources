use crate::BASE_URL;
use aidoku::{
	Chapter, Manga, Result,
	alloc::{String, Vec, vec},
	imports::{html::Document, net::Request, std::parse_date_with_options},
	prelude::*,
};

pub fn parse_profile_key(url: &str) -> Option<String> {
	url.split('#')
		.next()?
		.split_once('?')?
		.1
		.split('&')
		.find_map(|param| param.strip_prefix("url="))
		.filter(|key| !key.is_empty())
		.map(Into::into)
}

pub fn parse_entries(html: &Document) -> Vec<Manga> {
	html.select(".webcomic-result, .updatebox")
		.map(|results| {
			results
				.filter_map(|result| {
					Some(Manga {
						key: result
							.select_first("a[href*='comicprofile.php?']")?
							.attr("href")
							.and_then(|url| parse_profile_key(&url))?,
						title: result
							.select_first(".webcomic-result-title, .fpcomictitle")?
							.text()?,
						cover: result
							.select_first("a img:not([src$='.svg'])")
							.and_then(|img| img.attr("abs:src")),
						..Default::default()
					})
				})
				.collect()
		})
		.unwrap_or_default()
}

pub fn get_reader_page(url: &str) -> Result<Document> {
	open_reader_page(url, Request::get(url)?.html()?)
}

fn get_reader_pages(urls: &[String]) -> Result<Vec<Document>> {
	let requests = urls
		.iter()
		.map(|url| Ok(Request::get(url)?))
		.collect::<Result<Vec<_>>>()?;
	urls.iter()
		.zip(Request::send_all(requests))
		.map(|(url, response)| open_reader_page(url, response?.get_html()?))
		.collect()
}

fn open_reader_page(url: &str, mut html: Document) -> Result<Document> {
	// flagged comics show a content warning until its form is submitted
	if let Some(token) = html
		.select_first("form:has(input[name=proceed]) input[name=token]")
		.and_then(|input| input.attr("value"))
	{
		html = Request::post(url)?
			.header("Content-Type", "application/x-www-form-urlencoded")
			.header("Cookie", &format!("token={token}"))
			.body(format!("token={token}&proceed=View+Webcomic"))
			.html()?;
	}
	// the site explains when a comic doesn't exist or its author turned the reader off
	if html.select_first("#scroll-content").is_none() {
		let message = html
			.select_first(".errorbox .boxcontent")
			.and_then(|el| el.own_text())
			.unwrap_or_else(|| "Failed to load the comic".into());
		bail!("{message}");
	}
	Ok(html)
}

/// Fetches every comic in the archive, newest first
pub fn get_chapters(manga_key: &str) -> Result<Vec<Chapter>> {
	let archive = get_reader_page(&format!("{BASE_URL}/read/{manga_key}/archive"))?;

	let (groups, urls): (Vec<_>, Vec<_>) = archive
		.select("a:has(.archive-chapter)")
		.map(|links| {
			links
				.filter_map(|link| Some((link.text().unwrap_or_default(), link.attr("abs:href")?)))
				.unzip()
		})
		.unwrap_or_default();
	let lists = if urls.is_empty() {
		vec![(String::new(), archive)]
	} else {
		groups.into_iter().zip(get_reader_pages(&urls)?).collect()
	};

	let mut chapters = Vec::new();
	for (group, list) in lists {
		let next_pages = get_reader_pages(&next_page_urls(&list))?;
		for page in [list].iter().chain(&next_pages) {
			let Some(links) = page.select("a:has(.archive-comic)") else {
				continue;
			};
			for link in links {
				let Some(url) = link.attr("abs:href") else {
					continue;
				};
				let Some((_, key)) = url.trim_end_matches('/').rsplit_once('/') else {
					continue;
				};
				let title = link
					.select_first(".archive-comic-title")
					.and_then(|el| el.text())
					.filter(|title| !title.is_empty());
				let has_group = !group.is_empty() && group != "Unchaptered";
				chapters.push(Chapter {
					key: key.into(),
					title: match title {
						Some(title) if has_group && group != title => {
							Some(format!("{group} - {title}"))
						}
						None if has_group => Some(group.clone()),
						title => title,
					},
					date_uploaded: link
						.select_first(".archive-comic-date")
						.and_then(|el| el.text())
						.and_then(|date| parse_comic_date(&date)),
					url: Some(url),
					..Default::default()
				});
			}
		}
	}
	// whatever it groups
	chapters.sort_by_key(|chapter| chapter.date_uploaded);
	for (index, chapter) in chapters.iter_mut().enumerate() {
		chapter.chapter_number = Some(index as f32 + 1.0);
	}
	chapters.reverse();
	Ok(chapters)
}

fn next_page_urls(list: &Document) -> Vec<String> {
	list.select("a.vfpage")
		.and_then(|mut links| links.next_back())
		.and_then(|link| link.attr("abs:href"))
		.and_then(|url| {
			let (base, last) = url.rsplit_once('/')?;
			let last = last.parse::<i32>().ok()?;
			Some((2..=last).map(|page| format!("{base}/{page}")).collect())
		})
		.unwrap_or_default()
}

/// Parses author date formats (e.g. "22nd Dec 2026, 3:31 PM")
/// Time zone isn't in the archive, so times may be hours off
fn parse_comic_date(date: &str) -> Option<i64> {
	let date = date
		.replace(',', "")
		.split_whitespace()
		.map(|word| {
			if word.starts_with(|c: char| c.is_ascii_digit()) {
				word.trim_end_matches(|c: char| !c.is_ascii_digit())
			} else {
				word
			}
		})
		.collect::<Vec<_>>()
		.join(" ");
	[
		"d MMM yyyy h:mm a",
		"d.M.yyyy h:mm a",
		"MMMM d yyyy",
		"EEE d MMM yyyy",
		"EEE MMMM d yyyy",
	]
	.iter()
	.find_map(|format| parse_date_with_options(&date, *format, "en_US_POSIX", "UTC"))
}
