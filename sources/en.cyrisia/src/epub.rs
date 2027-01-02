use crate::markdown::{self, Styles};
use aidoku::{
	Page, PageContent, PageContext, Result,
	alloc::{String, Vec, vec},
	helpers::uri::decode_uri,
	imports::{
		html::{Document, Html},
		net::{Request, Response},
	},
	prelude::*,
};
use miniz_oxide::inflate::decompress_to_vec;

// Ends the key of a chapter of pictures
pub const ILLUSTRATIONS: &str = "#illustrations";

// Enough for nearly every book's file list, and for any
const TAIL: usize = 24_576;
const LONG_TAIL: usize = 131_072;
// Files closer than this share a request
const GAP: usize = 65_536;
// The app draws a whole chapter at once and runs out of memory on a volume
const CHAPTER_SIZE: usize = 120_000;
// Left out unless they hold more than this size
const FRONT_MATTER: [&str; 15] = [
	"about j-novel club",
	"advertisement",
	"advertisements",
	"contents",
	"copyright",
	"copyright page",
	"copyrights and credits",
	"cover",
	"ize newsletter",
	"newsletter",
	"table of contents",
	"table of contents page",
	"title page",
	"welcome",
	"yen newsletter",
];
const FRONT_MATTER_SIZE: usize = 20_000;
// Smaller pictures are logos and scene breaks
const PICTURE_SIZE: usize = 20_000;

struct Entry {
	name: String,
	start: usize,
	end: usize,
	size: usize,
	full_size: usize,
}

impl Entry {
	fn is(&self, extensions: &[&str]) -> bool {
		let name = self.name.to_ascii_lowercase();
		extensions.iter().any(|extension| name.ends_with(extension))
	}

	fn is_page(&self) -> bool {
		self.is(&[".htm", ".html", ".xhtml"])
	}

	fn is_illustration(&self) -> bool {
		self.full_size > PICTURE_SIZE
			&& self.is(&[".jpg", ".jpeg", ".png", ".gif", ".webp"])
			// The logo on a publisher's sign-up page
			&& !base_name(&self.name).starts_with("jnovel")
			// The small copy of the cover on a publisher's welcome page
			&& !self.name.ends_with("_c.jpg")
	}
}

struct Part {
	start: usize,
	data: Vec<u8>,
}

impl Part {
	fn new(response: &Response) -> Result<Self> {
		if response.status_code() >= 400 {
			bail!("Cyrisia didn't send this volume");
		}
		// No header means the whole book was sent
		let start = response
			.get_header("Content-Range")
			.and_then(|range| {
				range
					.strip_prefix("bytes ")?
					.split_once('-')?
					.0
					.parse()
					.ok()
			})
			.unwrap_or_default();
		Ok(Self {
			start,
			data: response.get_data()?,
		})
	}
}

// A little-endian number of two or four bytes
fn number(data: &[u8], at: usize, length: usize) -> Option<usize> {
	Some(
		data.get(at..at + length)?
			.iter()
			.rev()
			.fold(0, |value, &byte| (value << 8) | usize::from(byte)),
	)
}

fn entries(tail: &Part) -> Option<Vec<Entry>> {
	let data = &tail.data;
	let record = data.windows(4).rposition(|bytes| bytes == b"PK\x05\x06")?;
	let directory = number(data, record + 16, 4)?;
	let mut at = directory.checked_sub(tail.start)?;
	let mut entries = Vec::new();
	while data.get(at..at + 4)? == b"PK\x01\x02" {
		let name = number(data, at + 28, 2)?;
		entries.push(Entry {
			name: String::from_utf8_lossy(data.get(at + 46..at + 46 + name)?).into_owned(),
			start: number(data, at + 42, 4)?,
			end: directory,
			size: number(data, at + 20, 4)?,
			full_size: number(data, at + 24, 4)?,
		});
		at += 46 + name + number(data, at + 30, 2)? + number(data, at + 32, 2)?;
	}
	// A file ends where the next begins
	entries.sort_unstable_by_key(|entry| entry.start);
	let starts: Vec<usize> = entries.iter().skip(1).map(|entry| entry.start).collect();
	for (entry, start) in entries.iter_mut().zip(starts) {
		entry.end = start;
	}
	Some(entries)
}

// Takes the file from its own header on
pub fn unpack(data: &[u8], size: usize) -> Option<Vec<u8>> {
	let start = 30 + number(data, 26, 2)? + number(data, 28, 2)?;
	let file = data.get(start..)?;
	let file = &file[..size.min(file.len())];
	match number(data, 8, 2)? {
		0 => Some(file.into()),
		8 => decompress_to_vec(file).ok(),
		_ => None,
	}
}

fn read(entry: &Entry, parts: &[Part]) -> Option<String> {
	let data = parts
		.iter()
		.filter(|part| part.start <= entry.start)
		.find_map(|part| {
			part.data
				.get(entry.start - part.start..entry.end - part.start)
		})?;
	Some(String::from_utf8_lossy(&unpack(data, entry.size)?).into_owned())
}

fn base_name(path: &str) -> &str {
	path.rsplit('/').next().unwrap_or(path)
}

struct Book {
	// The signed address the site redirects to
	address: String,
	entries: Vec<Entry>,
}

impl Book {
	fn request(url: &str, referer: &str, tail: usize) -> Result<Request> {
		Ok(Request::get(url)?
			.header("Referer", referer)
			.header("Range", &format!("bytes=-{tail}")))
	}

	fn new(response: &Response) -> Option<Self> {
		Some(Self {
			address: response.get_url()?,
			entries: entries(&Part::new(response).ok()?)?,
		})
	}

	fn open(response: &Response, url: &str, referer: &str) -> Result<Option<Self>> {
		if let Some(book) = Self::new(response) {
			return Ok(Some(book));
		}
		Ok(Self::new(&Self::request(url, referer, LONG_TAIL)?.send()?))
	}

	fn requests(&self, wanted: impl Fn(&Entry) -> bool) -> Result<Vec<Request>> {
		let mut ranges: Vec<(usize, usize)> = Vec::new();
		for entry in self.entries.iter().filter(|entry| wanted(entry)) {
			match ranges.last_mut() {
				Some((_, end)) if entry.start < *end + GAP => *end = entry.end,
				_ => ranges.push((entry.start, entry.end)),
			}
		}
		ranges
			.into_iter()
			.map(|(start, end)| {
				Ok(Request::get(&self.address)?
					.header("Range", &format!("bytes={start}-{}", end - 1)))
			})
			.collect()
	}

	// An NCX file, or a page in newer books
	fn is_contents(&self, entry: &Entry) -> bool {
		if self.entries.iter().any(|entry| entry.is(&[".ncx"])) {
			entry.is(&[".ncx"])
		} else {
			entry.is_page() && ["nav", "toc"].iter().any(|word| entry.name.contains(word))
		}
	}

	// Without the table of contents
	fn reading_order(&self, parts: &[Part]) -> Option<Vec<&Entry>> {
		let package = self.entries.iter().find(|entry| entry.is(&[".opf"]))?;
		let folder = &package.name[..package.name.rfind('/').map_or(0, |index| index + 1)];
		let html = Html::parse(read(package, parts)?.replace("opf:", "")).ok()?;
		let contents = html
			.select_first("guide reference[type=toc]")
			.and_then(|reference| reference.attr("href"));
		let files: Vec<(String, String)> = html
			.select("manifest item:not([properties~=nav])")?
			.filter_map(|item| Some((item.attr("id")?, item.attr("href")?)))
			.filter(|(_, href)| contents.as_ref() != Some(href))
			.collect();
		Some(
			html.select("spine itemref")?
				.filter_map(|item| {
					let id = item.attr("idref")?;
					let (_, href) = files.iter().find(|(file, _)| *file == id)?;
					let name = format!("{folder}{}", decode_uri(href));
					self.entries.iter().find(|entry| entry.name == name)
				})
				.collect(),
		)
	}

	// Parsing every page of a series would take too long
	fn pictures(&self, page: &str) -> impl Iterator<Item = &Entry> {
		page.split("<im").skip(1).filter_map(|tag| {
			let tag = tag.split('>').next()?;
			let (_, value) = tag.split_once("src=").or_else(|| tag.split_once("href="))?;
			let path = decode_uri(value.split(['"', '\'']).nth(1)?);
			self.entries
				.iter()
				.find(|entry| base_name(&entry.name) == base_name(&path))
		})
	}

	// A chapter with pictures in its text is followed by one of those
	fn sections(&self, parts: &[Part], show_illustrations: bool) -> Option<Vec<Section>> {
		let order = self.reading_order(parts)?;
		let points = self
			.entries
			.iter()
			.find(|entry| self.is_contents(entry))
			.and_then(|entry| contents(&Html::parse(read(entry, parts)?).ok()?))
			.unwrap_or_default();
		let mut starts: Vec<(usize, String)> = Vec::new();
		for (title, href) in points {
			let file = decode_uri(href.split('#').next().unwrap_or_default());
			let index = order
				.iter()
				.position(|entry| base_name(&entry.name) == base_name(&file));
			// Headings inside a chapter point at the same file
			if let Some(index) = index
				&& starts.iter().all(|(start, _)| *start != index)
			{
				let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
				starts.push((index, title));
			}
		}
		starts.sort_unstable_by_key(|(start, _)| *start);
		// The app skips a chapter titled like the one before it
		starts.dedup_by(|next, chapter| next.1.eq_ignore_ascii_case(&chapter.1));
		match starts.first_mut() {
			Some((start, _)) => *start = 0,
			None => starts.push((0, String::new())),
		}
		let ends: Vec<usize> = starts
			.iter()
			.skip(1)
			.map(|(start, _)| *start)
			.chain([order.len()])
			.collect();
		let pages = |start: usize, end: usize| {
			order[start..end]
				.iter()
				.filter_map(|entry| read(entry, parts))
		};
		let mut sections = Vec::new();
		// The first page no chapter has shown yet
		let mut unseen = 0;
		for ((start, title), end) in starts.into_iter().zip(ends) {
			let size: usize = order[start..end].iter().map(|entry| entry.full_size).sum();
			if size <= FRONT_MATTER_SIZE && FRONT_MATTER.contains(&title.to_lowercase().as_str()) {
				continue;
			}
			let count = size.div_ceil(CHAPTER_SIZE).max(1);
			sections.extend((1..=count).map(|part| Section {
				title: match (title.as_str(), count) {
					(title, 1) => title.into(),
					("", _) => format!("Part {part}"),
					(title, _) => format!("{title} (Part {part})"),
				},
				start,
				end,
				part,
				count,
				is_pictures: false,
			}));
			// Pictures on skipped pages join the next chapter's, except the cover
			if show_illustrations
				&& pages(unseen.max(1).min(end), end)
					.any(|page| self.pictures(&page).any(Entry::is_illustration))
				&& pages(start, end).any(|page| has_text(&page))
			{
				sections.push(Section {
					title: match title.as_str() {
						"" => "Illustrations".into(),
						title => format!("{title} - Illustrations"),
					},
					start: unseen.max(1).min(end),
					end,
					part: 1,
					count: 1,
					is_pictures: true,
				});
			}
			unseen = end;
		}
		Some(sections)
	}
}

fn has_text(page: &str) -> bool {
	page.split_once("<body").is_some_and(|(_, body)| {
		body.split('>')
			.skip(1)
			.any(|text| !text.split('<').next().unwrap_or_default().trim().is_empty())
	})
}

fn contents(html: &Document) -> Option<Vec<(String, String)>> {
	let points: Vec<(String, String)> = html
		.select("navmap navpoint")?
		.filter_map(|point| {
			Some((
				point.select_first("text")?.text()?,
				point.select_first("content")?.attr("src")?,
			))
		})
		.collect();
	if !points.is_empty() {
		return Some(points);
	}
	Some(
		html.select_first("nav")?
			.select("a")?
			.filter_map(|link| Some((link.text()?, link.attr("href")?)))
			.collect(),
	)
}

// A range of pages, and which part of their text when that is long
pub struct Section {
	pub title: String,
	start: usize,
	end: usize,
	part: usize,
	count: usize,
	is_pictures: bool,
}

impl Section {
	pub fn key(&self, file: &str) -> String {
		let Self {
			start,
			end,
			part,
			count,
			is_pictures,
			..
		} = self;
		let suffix = if *is_pictures { ILLUSTRATIONS } else { "" };
		format!("{file}#{start}-{end}-{part}-{count}{suffix}")
	}

	pub fn from_key(key: &str) -> (&str, Option<Self>) {
		let section = key.rsplit_once(".epub#").and_then(|(name, section)| {
			let mut numbers = section.split('-').map(|number| number.parse().ok());
			let section = Self {
				title: String::new(),
				start: numbers.next()??,
				end: numbers.next()??,
				part: numbers.next()??,
				count: numbers.next()??,
				is_pictures: false,
			};
			Some((&key[..name.len() + ".epub".len()], section))
		});
		match section {
			Some((file, section)) => (file, Some(section)),
			None => (key, None),
		}
	}

	// Cut between paragraphs
	pub fn cut(&self, text: &str) -> String {
		let size = text.len().div_ceil(self.count.max(1)).max(1);
		let mut start = 0;
		let mut paragraphs = Vec::new();
		for paragraph in text.split("\n\n") {
			if start / size + 1 == self.part {
				paragraphs.push(paragraph);
			}
			start += paragraph.len() + 2;
		}
		paragraphs.join("\n\n")
	}
}

fn send(requests: Vec<Request>) -> Result<Vec<Part>> {
	// The app answers an empty batch with an error
	if requests.is_empty() {
		return Ok(Vec::new());
	}
	Request::send_all(requests)
		.into_iter()
		.map(|response| Part::new(&response?))
		.collect()
}

// Each volume's chapters, if it can be read, and whether it is illustrated
pub fn chapters(
	volumes: &[(String, String)],
	show_illustrations: bool,
) -> Result<Vec<(Vec<Section>, bool)>> {
	let requests = volumes
		.iter()
		.map(|(url, referer)| Book::request(url, referer, TAIL))
		.collect::<Result<Vec<_>>>()?;
	let books = Request::send_all(requests)
		.into_iter()
		.zip(volumes)
		.map(|(response, (url, referer))| Book::open(&response?, url, referer))
		.collect::<Result<Vec<_>>>()?;

	let mut requests = Vec::new();
	let mut counts = Vec::new();
	for book in &books {
		let wanted = match book {
			Some(book) => book.requests(|entry| {
				entry.is(&[".opf"])
					|| book.is_contents(entry)
					|| show_illustrations && entry.is_page()
			})?,
			None => Vec::new(),
		};
		counts.push(wanted.len());
		requests.extend(wanted);
	}
	let mut parts = send(requests)?.into_iter();
	Ok(books
		.iter()
		.zip(counts)
		.map(|(book, count)| {
			let parts: Vec<Part> = parts.by_ref().take(count).collect();
			book.as_ref()
				.and_then(|book| {
					let pictures = book.entries.iter().filter(|entry| entry.is_illustration());
					// One is the cover
					Some((
						book.sections(&parts, show_illustrations)?,
						pictures.count() > 1,
					))
				})
				.unwrap_or_default()
		})
		.collect())
}

// A volume is mostly pictures, so only its text is downloaded
fn download(url: &str, referer: &str) -> Result<(Book, Vec<Part>)> {
	let response = Book::request(url, referer, TAIL)?.send()?;
	let Some(book) = Book::open(&response, url, referer)? else {
		bail!("This volume isn't a readable EPUB");
	};
	let parts = send(book.requests(|entry| entry.is_page() || entry.is(&[".opf", ".css"]))?)?;
	Ok((book, parts))
}

fn page(entry: &Entry, parts: &[Part]) -> Result<String> {
	read(entry, parts).ok_or_else(|| error!("Part of this volume couldn't be unpacked"))
}

// Each picture once
fn picture_pages(url: &str, referer: &str, pictures: Vec<&Entry>) -> Vec<Page> {
	let mut starts = Vec::new();
	pictures
		.into_iter()
		.filter(|entry| {
			let is_new = !starts.contains(&entry.start);
			starts.push(entry.start);
			is_new
		})
		.map(|entry| {
			let mut headers = PageContext::new();
			headers.insert("Referer".into(), referer.into());
			headers.insert(
				"Range".into(),
				format!("bytes={}-{}", entry.start, entry.end - 1),
			);
			Page {
				// The app caches pictures by address
				content: PageContent::url_context(
					format!("{url}?picture={}", entry.start),
					headers,
				),
				..Default::default()
			}
		})
		.collect()
}

pub fn illustrations(url: &str, referer: &str, section: Option<&Section>) -> Result<Vec<Page>> {
	let (book, parts) = download(url, referer)?;
	let order = book.reading_order(&parts).unwrap_or_default();
	let order = match section {
		Some(section) => order.get(section.start..section.end).unwrap_or_default(),
		None => &order,
	};
	let mut pictures = Vec::new();
	for entry in order {
		pictures.extend(book.pictures(&page(entry, &parts)?));
	}
	pictures.retain(|entry| entry.is_illustration());
	Ok(picture_pages(url, referer, pictures))
}

pub fn pages(url: &str, referer: &str, section: Option<&Section>) -> Result<Vec<Page>> {
	let (book, parts) = download(url, referer)?;
	let Some(order) = book.reading_order(&parts) else {
		bail!("This volume has no reading order");
	};
	let order = match section {
		Some(section) => order.get(section.start..section.end).unwrap_or_default(),
		None => &order,
	};
	let mut styles = Styles::default();
	for entry in book.entries.iter().filter(|entry| entry.is(&[".css"])) {
		styles.add(&read(entry, &parts).unwrap_or_default());
	}

	let mut texts = Vec::new();
	let mut pictures = Vec::new();
	for entry in order {
		let page = page(entry, &parts)?;
		// The parser takes all text after an empty <title/> as the title
		let body = page
			.find("<body")
			.map_or(page.as_str(), |start| &page[start..]);
		if let Some(body) = Html::parse(body)?.select_first("body") {
			let text = markdown::parse(&body, &styles);
			if !text.is_empty() {
				texts.push(text);
			}
		}
		pictures.extend(book.pictures(&page));
	}
	if texts.is_empty() {
		// Pictures alone open in the comic reader
		return Ok(picture_pages(url, referer, pictures));
	}
	let text = texts.join("\n\n");
	// The text reader needs a single text page
	Ok(vec![Page {
		content: PageContent::text(match section {
			Some(section) => section.cut(&text),
			None => text,
		}),
		..Default::default()
	}])
}
