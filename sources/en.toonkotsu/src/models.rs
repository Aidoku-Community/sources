use crate::{
	api::{BASE_URL, CDN_URL},
	rsc::Flight,
	settings,
};
use aidoku::{
	Chapter, ContentRating, HashMap, Manga, MangaStatus, Viewer,
	alloc::{String, Vec, format, vec},
	imports::std::parse_date_with_options,
};
use serde::{Deserialize, Deserializer, de::DeserializeOwned};
use serde_json::Value;

/// Server components write an unset value as `"$undefined"` and a shared one as a `"$..."`
/// reference, which read as missing.
fn present<'de, D: Deserializer<'de>, T: DeserializeOwned>(
	deserializer: D,
) -> Result<Option<T>, D::Error> {
	Ok(serde_json::from_value(Value::deserialize(deserializer)?).ok())
}

/// Chapter and volume numbers come as strings.
fn number<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<f32>, D::Error> {
	Ok(match Value::deserialize(deserializer)? {
		Value::Number(number) => number.as_f64().map(|number| number as f32),
		Value::String(text) => text.trim().parse().ok(),
		_ => None,
	})
}

#[derive(Deserialize, Default)]
pub struct Editions {
	e: Option<String>,
	o: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
	pub id: String,
	title: String,
	cover: Option<String>,
	status: Option<String>,
	#[serde(default)]
	authors: Vec<String>,
	#[serde(default)]
	artists: Vec<String>,
	original_language: Option<String>,
	pub publisher: Option<String>,
	#[serde(default)]
	pub tag_names: Vec<String>,
	#[serde(default, deserialize_with = "present")]
	adult: Option<bool>,
	#[serde(default, deserialize_with = "present")]
	suggestive: Option<bool>,
	#[serde(default, deserialize_with = "present")]
	native: Option<String>,
	#[serde(default, deserialize_with = "present")]
	editions: Option<Editions>,
}

/// What the settings leave out of a feed that doesn't filter for them.
pub struct Shown {
	pub ratings: Vec<String>,
	pub origins: Vec<String>,
	pub tags: Vec<String>,
	pub publishers: Vec<String>,
}

impl Shown {
	pub fn new() -> Self {
		Self {
			ratings: settings::content_ratings(),
			origins: settings::origins(),
			tags: settings::blocked_tags(),
			publishers: settings::blocked_publishers(),
		}
	}

	pub fn allows(&self, card: &Card) -> bool {
		let allows = |rating: &str| self.ratings.iter().any(|value| value == rating);
		// Cards flag erotica and pornographic titles alike as adult.
		let rating_allowed = if card.adult == Some(true) {
			allows("erotica") || allows("pornographic")
		} else if card.suggestive == Some(true) {
			allows("suggestive")
		} else {
			allows("safe")
		};
		rating_allowed
			&& card
				.original_language
				.as_ref()
				.is_none_or(|origin| self.origins.contains(origin))
			&& !card.tag_names.iter().any(|tag| self.tags.contains(tag))
			&& card
				.publisher
				.as_ref()
				.is_none_or(|publisher| !self.publishers.contains(publisher))
	}
}

impl Card {
	/// A title page's own card refers elsewhere in the payload for its credits, so this takes the
	/// copy that carries them.
	pub fn on_page(flight: &Flight, key: &str) -> Option<Self> {
		flight.find(|object| {
			object.get("id").and_then(Value::as_str) == Some(key)
				&& object.get("authors").is_some_and(Value::is_array)
		})
	}

	fn title(&mut self) -> String {
		match self.native.take() {
			Some(native) if settings::native_titles() && !native.is_empty() => native,
			_ => core::mem::take(&mut self.title),
		}
	}

	fn cover(&mut self, editions: Option<&Editions>) -> Option<String> {
		let editions = editions.or(self.editions.as_ref());
		let edition = if settings::original_covers() {
			editions.and_then(|editions| editions.o.as_deref().map(|o| format!("ed-o-{o}.webp")))
		} else {
			editions.and_then(|editions| editions.e.as_deref().map(|e| format!("ed-e-{e}.webp")))
		};
		let file = edition.or_else(|| self.cover.take())?;
		// Covers are bare file names, so the size starts the query.
		Some(format!("{CDN_URL}/api/cover/{}/{file}?s=512", self.id))
	}

	fn content_rating(&self) -> ContentRating {
		if self.adult == Some(true) {
			ContentRating::NSFW
		} else if self.suggestive == Some(true) {
			ContentRating::Suggestive
		} else {
			ContentRating::Safe
		}
	}

	pub fn into_full_manga(
		mut self,
		editions: Option<&Editions>,
		extra_tags: Vec<String>,
	) -> Manga {
		let viewer = if self.tag_names.iter().any(|tag| tag == "Longstrip") {
			Viewer::Webtoon
		} else {
			match self.original_language.as_deref() {
				Some("ko" | "zh") => Viewer::Webtoon,
				Some("ja") => Viewer::RightToLeft,
				Some("en") => Viewer::LeftToRight,
				_ => Viewer::Unknown,
			}
		};
		let mut tags = core::mem::take(&mut self.tag_names);
		tags.extend(extra_tags);
		tags.sort_unstable_by_key(|tag| tag.to_lowercase());
		tags.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
		let mut artists = core::mem::take(&mut self.artists);
		artists.retain(|artist| !self.authors.contains(artist));
		Manga {
			title: self.title(),
			cover: self.cover(editions),
			url: Some(format!("{BASE_URL}/manga/{}", self.id)),
			artists: (!artists.is_empty()).then_some(artists),
			tags: (!tags.is_empty()).then_some(tags),
			status: match self.status.as_deref() {
				Some("ongoing") => MangaStatus::Ongoing,
				Some("completed") => MangaStatus::Completed,
				Some("hiatus") => MangaStatus::Hiatus,
				Some("cancelled") => MangaStatus::Cancelled,
				_ => MangaStatus::Unknown,
			},
			content_rating: self.content_rating(),
			viewer,
			authors: (!self.authors.is_empty()).then_some(self.authors),
			key: self.id,
			..Default::default()
		}
	}
}

impl From<Card> for Manga {
	fn from(mut card: Card) -> Self {
		Manga {
			title: card.title(),
			cover: card.cover(None),
			url: Some(format!("{BASE_URL}/manga/{}", card.id)),
			content_rating: card.content_rating(),
			key: card.id,
			..Default::default()
		}
	}
}

#[derive(Deserialize)]
pub struct CardList {
	#[serde(default)]
	pub items: Vec<Card>,
	/// Browse numbers its pages from zero.
	pub pages: Option<i32>,
}

#[derive(Deserialize)]
pub struct LatestItem {
	pub manga: Card,
	#[serde(default)]
	pub chapters: Vec<ChapterEntry>,
}

#[derive(Deserialize)]
pub struct LatestList {
	#[serde(default)]
	pub items: Vec<LatestItem>,
}

#[derive(Deserialize)]
pub struct ChapterEntry {
	pub id: String,
	#[serde(default, deserialize_with = "number")]
	volume: Option<f32>,
	#[serde(default, deserialize_with = "number")]
	number: Option<f32>,
	title: Option<String>,
	pub pages: Option<i32>,
	date: Option<String>,
	#[serde(default)]
	pub groups: Vec<String>,
	thumb: Option<String>,
	/// Another group's upload of a chapter the site lists once.
	#[serde(default)]
	pub alt: bool,
}

pub fn group_key(name: &str) -> String {
	let name = name.trim().to_lowercase();
	let name = name
		.strip_suffix("(official)")
		.or_else(|| name.strip_suffix('✓'))
		.unwrap_or(&name);
	name.trim().into()
}

impl ChapterEntry {
	/// As on the site: hidden only when every credit is blocked, and a joint "A & B" credit
	/// counts when it splits into blocked names.
	pub fn blocked_by(&self, blocked: &[String]) -> bool {
		!blocked.is_empty()
			&& !self.groups.is_empty()
			&& self.groups.iter().all(|group| {
				let parts: Vec<&str> = group.split(" & ").collect();
				let mut splits = vec![true];
				for end in 1..=parts.len() {
					let split = (0..end).any(|start| {
						splits[start]
							&& blocked.contains(&group_key(&parts[start..end].join(" & ")))
					});
					splits.push(split);
				}
				splits[parts.len()]
			})
	}

	/// Official numbering can restart each volume.
	fn slot(&self, numbers_reset: bool) -> String {
		if numbers_reset {
			format!("{:?}|{:?}", self.volume, self.number)
		} else {
			format!("{:?}", self.number)
		}
	}
}

fn base36(mut value: u32) -> String {
	let mut digits = Vec::new();
	loop {
		digits.push(char::from_digit(value % 36, 36).unwrap_or('0'));
		value /= 36;
		if value == 0 {
			break;
		}
	}
	digits.into_iter().rev().collect()
}

impl From<ChapterEntry> for Chapter {
	fn from(entry: ChapterEntry) -> Self {
		let scanlators: Vec<String> = entry
			.groups
			.into_iter()
			.filter_map(|group| {
				let group = group.trim();
				match group.strip_suffix(" (Official)") {
					Some(name) => Some(format!("{} ✓", name.trim())),
					None => (!group.is_empty()).then(|| group.into()),
				}
			})
			.collect();
		// The site's own thumbnail url, versioned by a djb2 hash of the thumb in base 36.
		let thumbnail = entry.thumb.map(|thumb| {
			let hash = thumb.bytes().fold(5381u32, |hash, byte| {
				(hash << 5).wrapping_add(hash).wrapping_add(byte.into())
			});
			format!(
				"{BASE_URL}/api/chapter-thumb/{}?w=160&v={}",
				entry.id,
				base36(hash)
			)
		});
		Chapter {
			url: Some(format!("{BASE_URL}/read/{}", entry.id)),
			key: entry.id,
			title: entry.title.filter(|title| !title.trim().is_empty()),
			chapter_number: entry.number,
			volume_number: entry.volume,
			// Older chapters carry only the day.
			date_uploaded: entry.date.as_deref().and_then(|date| {
				[
					"yyyy-MM-dd'T'HH:mm:ss.SSSXXX",
					"yyyy-MM-dd'T'HH:mm:ssXXX",
					"yyyy-MM-dd",
				]
				.into_iter()
				.find_map(|format| parse_date_with_options(date, format, "en_US_POSIX", "UTC"))
			}),
			scanlators: (!scanlators.is_empty()).then_some(scanlators),
			thumbnail,
			..Default::default()
		}
	}
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterList {
	#[serde(default)]
	pub chapters: Vec<ChapterEntry>,
	#[serde(default)]
	pub numbers_reset: bool,
}

impl ChapterList {
	/// Newest first, one row per group and chapter as the site lists them. Deduplicating keeps
	/// the upload the site shows for each number, or another group's when that one is
	/// blocked; unnumbered chapters all stay.
	pub fn into_chapters(self, blocked: &[String], deduplicate: bool) -> Vec<Chapter> {
		let mut kept: Vec<ChapterEntry> = Vec::new();
		let mut slots: HashMap<String, usize> = HashMap::new();
		for entry in self.chapters {
			if entry.blocked_by(blocked) {
				continue;
			}
			if !deduplicate || entry.number.is_none() {
				kept.push(entry);
				continue;
			}
			match slots.get(&entry.slot(self.numbers_reset)) {
				Some(&index) => {
					if kept[index].alt && !entry.alt {
						kept[index] = entry;
					}
				}
				None => {
					slots.insert(entry.slot(self.numbers_reset), kept.len());
					kept.push(entry);
				}
			}
		}
		kept.into_iter().rev().map(Into::into).collect()
	}
}

#[derive(Deserialize)]
pub struct Tag {
	pub name: String,
	pub group: String,
}

#[derive(Deserialize)]
pub struct TagList {
	pub tags: Vec<Tag>,
}

#[derive(Deserialize)]
pub struct Publisher {
	pub name: String,
}

#[derive(Deserialize)]
pub struct PublisherList {
	pub publishers: Vec<Publisher>,
}

#[derive(Deserialize)]
pub struct Synopsis {
	pub text: String,
}

#[derive(Deserialize)]
pub struct DetailedTag {
	pub name: String,
	#[serde(default)]
	pub spoiler: bool,
	#[serde(default)]
	pub rated: u8,
}

#[derive(Deserialize)]
pub struct DetailedTags {
	pub tags: Vec<DetailedTag>,
}

#[derive(Deserialize)]
pub struct CoverEditions {
	pub editions: Editions,
}
