use crate::{
	BASE_URL,
	markdown::{self, Styles},
};
use aidoku::{
	Page, PageContent, PageContext, Result,
	alloc::{String, Vec, string::ToString, vec},
	helpers::uri::decode_uri,
	imports::{canvas::ImageRef, html::Html},
	prelude::*,
};
use miniz_oxide::inflate::decompress_to_vec;

// Smaller pictures are logos and scene breaks
const PICTURE_SIZE: usize = 20_000;
// A publisher's own pages, by file name
const FRONT_MATTER: [&str; 6] = [
	"copyright",
	"newsletter",
	"newslettersignup",
	"signup",
	"toc",
	"welcome",
];

struct Entry {
	name: String,
	start: usize,
	size: usize,
	full_size: usize,
}

impl Entry {
	fn is(&self, extensions: &[&str]) -> bool {
		let name = self.name.to_ascii_lowercase();
		extensions.iter().any(|extension| name.ends_with(extension))
	}

	fn is_front_matter(&self) -> bool {
		let name = base_name(&self.name).to_ascii_lowercase();
		name.split_once('.')
			.is_some_and(|(name, _)| FRONT_MATTER.contains(&name))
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

// A little-endian number of two or four bytes
fn number(data: &[u8], at: usize, length: usize) -> Option<usize> {
	Some(
		data.get(at..at + length)?
			.iter()
			.rev()
			.fold(0, |value, &byte| (value << 8) | usize::from(byte)),
	)
}

fn entries(data: &[u8]) -> Option<Vec<Entry>> {
	let record = data.windows(4).rposition(|bytes| bytes == b"PK\x05\x06")?;
	let mut at = number(data, record + 16, 4)?;
	let mut entries = Vec::new();
	while data.get(at..at + 4)? == b"PK\x01\x02" {
		let name = number(data, at + 28, 2)?;
		entries.push(Entry {
			name: String::from_utf8_lossy(data.get(at + 46..at + 46 + name)?).into_owned(),
			start: number(data, at + 42, 4)?,
			size: number(data, at + 20, 4)?,
			full_size: number(data, at + 24, 4)?,
		});
		at += 46 + name + number(data, at + 30, 2)? + number(data, at + 32, 2)?;
	}
	Some(entries)
}

fn base_name(path: &str) -> &str {
	path.rsplit('/').next().unwrap_or(path)
}

pub struct Book<'a> {
	data: &'a [u8],
	entries: Vec<Entry>,
}

impl<'a> Book<'a> {
	pub fn new(data: &'a [u8]) -> Option<Self> {
		Some(Self {
			data,
			entries: entries(data)?,
		})
	}

	fn unpack(&self, entry: &Entry) -> Option<Vec<u8>> {
		let header = self.data.get(entry.start..)?;
		let start = 30 + number(header, 26, 2)? + number(header, 28, 2)?;
		let file = header.get(start..start + entry.size)?;
		match number(header, 8, 2)? {
			0 => Some(file.into()),
			8 => decompress_to_vec(file).ok(),
			_ => None,
		}
	}

	fn read(&self, entry: &Entry) -> Result<String> {
		let Some(data) = self.unpack(entry) else {
			bail!("Part of this volume couldn't be unpacked");
		};
		Ok(String::from_utf8_lossy(&data).into_owned())
	}

	// Without the table of contents and publisher's pages
	fn reading_order(&self) -> Result<Vec<&Entry>> {
		let Some(package) = self.entries.iter().find(|entry| entry.is(&[".opf"])) else {
			bail!("This volume has no reading order");
		};
		let folder = &package.name[..package.name.rfind('/').map_or(0, |index| index + 1)];
		let html = Html::parse(self.read(package)?.replace("opf:", ""))?;
		let contents = html
			.select_first("guide reference[type=toc]")
			.and_then(|reference| reference.attr("href"));
		let files: Vec<(String, String)> = html
			.select("manifest item:not([properties~=nav])")
			.into_iter()
			.flatten()
			.filter_map(|item| Some((item.attr("id")?, item.attr("href")?)))
			.filter(|(_, href)| contents.as_ref() != Some(href))
			.collect();
		Ok(html
			.select("spine itemref")
			.into_iter()
			.flatten()
			.filter_map(|item| {
				let id = item.attr("idref")?;
				let (_, href) = files.iter().find(|(file, _)| *file == id)?;
				let name = format!("{folder}{}", decode_uri(href));
				self.entries
					.iter()
					.find(|entry| entry.name == name && !entry.is_front_matter())
			})
			.collect())
	}

	// Searched as text, since a picture can also be an SVG's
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

	pub fn picture(&self, start: usize) -> Result<ImageRef> {
		let Some(data) = self
			.entries
			.iter()
			.find(|entry| entry.start == start)
			.and_then(|entry| self.unpack(entry))
		else {
			bail!("This picture couldn't be unpacked");
		};
		Ok(ImageRef::new(&data))
	}

	// `process_page_image` swaps the site's icon for each picture. The app freezes on image pages.
	fn picture_pages(url: &str, pictures: Vec<&Entry>) -> Vec<Page> {
		let (_, book) = url.split_once('?').unwrap_or_default();
		let mut starts = Vec::new();
		pictures
			.into_iter()
			.filter(|entry| {
				let is_new = !starts.contains(&entry.start);
				starts.push(entry.start);
				is_new
			})
			.map(|entry| {
				let mut context = PageContext::new();
				context.insert("book".into(), url.into());
				context.insert("picture".into(), entry.start.to_string());
				Page {
					// The app caches pictures by address
					content: PageContent::url_context(
						format!(
							"{BASE_URL}/image/favicon-96x96.png?{book}&picture={}",
							entry.start
						),
						context,
					),
					..Default::default()
				}
			})
			.collect()
	}

	pub fn illustrations(&self, url: &str) -> Result<Vec<Page>> {
		let mut pictures = Vec::new();
		for entry in self.reading_order()? {
			pictures.extend(self.pictures(&self.read(entry)?));
		}
		pictures.retain(|entry| entry.is_illustration());
		if pictures.is_empty() {
			// An error would stop a reader moving on to the next volume
			return Ok(vec![Page {
				content: PageContent::text("This volume has no illustrations."),
				..Default::default()
			}]);
		}
		Ok(Self::picture_pages(url, pictures))
	}

	// The text between two equal cuts of the book, at paragraphs
	pub fn pages(&self, url: &str, part: usize, count: usize) -> Result<Vec<Page>> {
		let order = self.reading_order()?;
		let mut styles = Styles::default();
		for entry in self.entries.iter().filter(|entry| entry.is(&[".css"])) {
			styles.add(&self.read(entry)?);
		}

		let size: usize = order.iter().map(|entry| entry.full_size).sum();
		let cuts = size * (part - 1) / count..size * part / count;
		let mut texts = Vec::new();
		let mut pictures = Vec::new();
		let mut end = 0;
		for entry in order {
			let start = end;
			end += entry.full_size;
			if end <= cuts.start || start >= cuts.end {
				continue;
			}
			let page = self.read(entry)?;
			// The parser takes all text after an empty <title/> as the title
			let body = page
				.find("<body")
				.map_or(page.as_str(), |start| &page[start..]);
			if let Some(body) = Html::parse(body)?.select_first("body") {
				let text = markdown::parse(&body, &styles);
				// The product overflows 32 bits
				let (length, size) = (text.len() as u64, entry.full_size as u64);
				let mut at = 0;
				for paragraph in text.split("\n\n").filter(|text| !text.is_empty()) {
					if cuts.contains(&(start + (at * size / length) as usize)) {
						texts.push(String::from(paragraph));
					}
					at += paragraph.len() as u64 + 2;
				}
			}
			pictures.extend(self.pictures(&page));
		}
		if texts.is_empty() {
			if pictures.is_empty() {
				bail!("Bunkobon has nothing to show for this part");
			}
			return Ok(Self::picture_pages(url, pictures));
		}
		// The text reader needs a single text page
		Ok(vec![Page {
			content: PageContent::text(texts.join("\n\n")),
			..Default::default()
		}])
	}
}
