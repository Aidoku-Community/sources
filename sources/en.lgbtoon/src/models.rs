use crate::api::BASE_URL;
use aidoku::{
	AidokuError, Chapter, ContentRating, HashMap, Manga, MangaStatus, MangaWithChapter, Result,
	Viewer,
	alloc::{String, Vec, format, vec},
	imports::{html::Html, std::parse_date_with_options},
	prelude::*,
};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct ApiResponse<T> {
	pub data: T,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TitleList {
	pub items: Vec<Title>,
	pub page: i32,
	pub total_pages: i32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Title {
	slug: Option<String>,
	title: Option<String>,
	cover: Option<String>,
	#[serde(default)]
	tags: Vec<String>,
	author: Option<String>,
	synopsis: Option<String>,
	status: Option<String>,
	#[serde(default)]
	is18plus: bool,
	chapter_href: Option<String>,
	latest_chapter_num: Option<f32>,
	updated_at: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Detail {
	slug: String,
	title: String,
	poster: Option<String>,
	#[serde(rename = "type")]
	kind: Option<String>,
	status: Option<String>,
	content_rating: Option<String>,
	#[serde(default)]
	is18plus: bool,
	#[serde(default)]
	genres: Vec<Entity>,
	#[serde(default)]
	themes: Vec<Entity>,
	#[serde(default)]
	authors: Vec<Entity>,
	#[serde(default)]
	artists: Vec<Entity>,
	synopsis_html: Option<String>,
	#[serde(default)]
	pub chapters: Vec<ChapterItem>,
}

#[derive(Deserialize)]
struct Entity {
	title: String,
}

#[derive(Deserialize)]
pub struct ChapterItem {
	pub id: String,
	pub number: f32,
	name: Option<String>,
	source: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reader {
	pub chapter_id: String,
	pub initial_pages: Vec<String>,
}

fn status(value: Option<&str>) -> MangaStatus {
	match value.map(str::to_lowercase).as_deref() {
		Some("ongoing" | "releasing") => MangaStatus::Ongoing,
		Some("completed" | "finished") => MangaStatus::Completed,
		Some("on_hiatus" | "hiatus") => MangaStatus::Hiatus,
		Some("discontinued" | "cancelled") => MangaStatus::Cancelled,
		_ => MangaStatus::Unknown,
	}
}

// The site leaves `is18plus` false and `contentRating` `"safe"` even on titles tagged Adult or Smut.
fn rating(is18plus: bool, tier: Option<&str>, tags: &[String]) -> ContentRating {
	if is18plus
		|| matches!(tier, Some("erotica" | "pornographic"))
		|| tags
			.iter()
			.any(|tag| matches!(tag.as_str(), "Adult" | "Smut" | "Hentai"))
	{
		ContentRating::NSFW
	} else if tier == Some("suggestive")
		|| tags
			.iter()
			.any(|tag| matches!(tag.as_str(), "Ecchi" | "Mature" | "Sexual Violence"))
	{
		ContentRating::Suggestive
	} else if tier == Some("safe") || !tags.is_empty() {
		ContentRating::Safe
	} else {
		ContentRating::Unknown
	}
}

fn manga_url(slug: &str) -> String {
	format!("{BASE_URL}/title/{slug}")
}

// Missing credits arrive as `"Creator"` in `/api/titles` and `"Updating"` on detail pages.
fn names<'a>(values: impl Iterator<Item = &'a str>) -> Option<Vec<String>> {
	let mut out: Vec<String> = Vec::new();
	for part in values.flat_map(|value| value.split(',')) {
		let name = part.trim();
		if !name.is_empty()
			&& !matches!(name, "Creator" | "Updating")
			&& !out.iter().any(|known| known == name)
		{
			out.push(name.into());
		}
	}
	(!out.is_empty()).then_some(out)
}

fn line_text(line: &str) -> Option<String> {
	if line.contains(['&', '<']) {
		Html::parse(format!("<div id=text>{line}</div>"))
			.ok()?
			.select_first("#text")?
			.text()
	} else {
		Some(line.trim().into())
	}
}

// The site stores Markdown inside one `<p>`, with newlines as its line breaks.
pub fn synopsis_markdown(html: &str) -> Option<String> {
	let mut text = String::from(html);
	for (tags, markdown) in [
		(["<br>", "<br/>", "<br />"].as_slice(), "\n"),
		(&["</p>"], "\n\n"),
		(&["<b>", "</b>", "<strong>", "</strong>"], "**"),
		(&["<i>", "</i>", "<em>", "</em>"], "*"),
	] {
		for tag in tags {
			text = text.replace(tag, markdown);
		}
	}
	let lines: Vec<_> = text
		.lines()
		.map(|line| line_text(line).unwrap_or_default())
		.collect();
	let text = lines.join("  \n");
	let text = text.trim();
	(!text.is_empty()).then(|| text.into())
}

// Unnumbered prologues, notices and extras arrive with `number: 0` and a prose `name`.
fn chapter_meta(number: f32, raw_name: Option<&str>) -> (Option<f32>, Option<String>) {
	let Some(name) = raw_name.map(str::trim).filter(|name| {
		!name.is_empty()
			&& !matches!(
				*name,
				"OFFICIAL" | "OFFICIAL TRANSLATION" | "SCAN" | "SCANSLATION"
			)
	}) else {
		return (Some(number), None);
	};

	let name = match name
		.strip_prefix("Vol.")
		.and_then(|rest| rest.split_once(' '))
	{
		Some((_, rest)) if rest.starts_with("Ch.") => rest,
		_ => name,
	};
	let lower = name.to_ascii_lowercase();
	let prefix_len = if lower.starts_with("chapter") {
		Some(7)
	} else if lower.starts_with("ch.") || lower.starts_with("ch ") {
		Some(3)
	} else {
		None
	};

	if let Some(len) = prefix_len {
		let rest = name[len..].trim();
		if rest.parse::<f32>().ok() == Some(number) {
			return (Some(number), None);
		}
		let digits = rest
			.find(|c: char| !c.is_ascii_digit() && c != '.')
			.unwrap_or(rest.len());
		let title = if rest[..digits].parse::<f32>().ok() == Some(number) {
			&rest[digits..]
		} else {
			rest
		};
		let title = title.trim_start_matches([' ', ':', '-', '–']);
		let title =
			(!title.is_empty() && title.parse::<f32>().ok() != Some(number)).then(|| title.into());
		return (Some(number), title);
	}

	if name.parse::<f32>().ok() == Some(number) {
		return (Some(number), None);
	}
	let chapter_number = (number != 0.0).then_some(number);
	(chapter_number, Some(name.into()))
}

impl ChapterItem {
	pub fn is_same_chapter(&self, other: &Self) -> bool {
		let (number, title) = chapter_meta(self.number, self.name.as_deref());
		let (other_number, other_title) = chapter_meta(other.number, other.name.as_deref());
		number == other_number && (number.is_some() || title == other_title)
	}
}

impl Title {
	pub fn has_creator(&self, lower_name: &str) -> bool {
		self.author.as_deref().is_some_and(|author| {
			author
				.split(',')
				.any(|name| name.trim().to_lowercase() == lower_name)
		})
	}

	pub fn by_any_creator(&self, creators: &[String]) -> bool {
		self.author.as_deref().is_some_and(|author| {
			author
				.split(',')
				.any(|name| creators.contains(&name.trim().to_lowercase()))
		})
	}

	pub fn into_featured(mut self) -> Result<Manga> {
		let mut tags = core::mem::take(&mut self.tags);
		let authors = self.author.take();
		let description = self.synopsis.take();
		let content_rating = rating(self.is18plus, None, &tags);
		let mut manga = Manga::try_from(self)?;
		tags.sort_unstable();
		tags.dedup();
		manga.content_rating = content_rating;
		manga.tags = Some(tags);
		manga.authors = names(authors.as_deref().into_iter());
		manga.description = description.filter(|text| !text.trim().is_empty());
		Ok(manga)
	}

	pub fn into_latest(mut self) -> Option<MangaWithChapter> {
		let key = self.chapter_href.take()?.rsplit('/').next()?.into();
		let chapter = Chapter {
			key,
			chapter_number: self.latest_chapter_num,
			date_uploaded: self.updated_at.take().and_then(|date| {
				parse_date_with_options(date, "yyyy-MM-dd'T'HH:mm:ss.SSSXXX", "en_US_POSIX", "UTC")
			}),
			..Default::default()
		};
		Some(MangaWithChapter {
			manga: Manga::try_from(self).ok()?,
			chapter,
		})
	}
}

impl TryFrom<Title> for Manga {
	type Error = AidokuError;

	fn try_from(title: Title) -> Result<Self> {
		let (Some(key), Some(name)) = (
			title.slug.filter(|slug| !slug.is_empty()),
			title.title.filter(|name| !name.trim().is_empty()),
		) else {
			bail!("Series has no key or title");
		};
		let content_rating = rating(title.is18plus, None, &title.tags);
		Ok(Manga {
			key,
			title: name,
			cover: title.cover,
			status: status(title.status.as_deref()),
			content_rating,
			..Default::default()
		})
	}
}

impl From<Detail> for Manga {
	fn from(detail: Detail) -> Self {
		let mut tags: Vec<_> = detail
			.genres
			.into_iter()
			.chain(detail.themes)
			.map(|entity| entity.title)
			.collect();
		tags.sort_unstable();
		tags.dedup();
		let viewer = match detail.kind.as_deref().map(str::to_lowercase).as_deref() {
			Some("manhwa" | "manhua") => Viewer::Webtoon,
			_ if tags.iter().any(|tag| tag == "Long Strip") => Viewer::Webtoon,
			Some("manga") => Viewer::RightToLeft,
			_ => Viewer::Unknown,
		};
		let content_rating = rating(detail.is18plus, detail.content_rating.as_deref(), &tags);
		Manga {
			url: Some(manga_url(&detail.slug)),
			key: detail.slug,
			title: detail.title,
			cover: detail.poster,
			authors: names(detail.authors.iter().map(|entity| entity.title.as_str())),
			artists: names(detail.artists.iter().map(|entity| entity.title.as_str())),
			description: detail.synopsis_html.as_deref().and_then(synopsis_markdown),
			tags: Some(tags),
			status: status(detail.status.as_deref()),
			content_rating,
			viewer,
			..Default::default()
		}
	}
}

pub fn chapter_list(slug: &str, items: Vec<ChapterItem>, deduplicate: bool) -> Vec<Chapter> {
	let parsed: Vec<_> = items
		.into_iter()
		.filter(|item| !item.id.is_empty())
		.map(|item| {
			let (chapter_number, title) = chapter_meta(item.number, item.name.as_deref());
			(item, chapter_number, title)
		})
		.collect();

	let kept = if deduplicate {
		// ObjectIds start with a Unix timestamp in hex, so the smallest id is the earliest upload.
		let mut out: Vec<(ChapterItem, Option<f32>, Option<String>)> = Vec::new();
		let mut positions: HashMap<u32, usize> = HashMap::new();
		for entry in parsed {
			match entry.1 {
				Some(num) => match positions.get(&num.to_bits()) {
					Some(&pos) => {
						if entry.0.id < out[pos].0.id {
							out[pos] = entry;
						}
					}
					None => {
						positions.insert(num.to_bits(), out.len());
						out.push(entry);
					}
				},
				None => out.push(entry),
			}
		}
		out
	} else {
		parsed
	};

	kept.into_iter()
		.map(|(item, chapter_number, title)| Chapter {
			url: Some(format!("{}/chapter/{}", manga_url(slug), item.number)),
			date_uploaded: item
				.id
				.get(..8)
				.and_then(|time| i64::from_str_radix(time, 16).ok()),
			key: item.id,
			title,
			chapter_number,
			scanlators: item.source.map(|source| vec![source]),
			..Default::default()
		})
		.collect()
}
