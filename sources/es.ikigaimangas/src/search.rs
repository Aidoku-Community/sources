use aidoku::{
	Manga, Result,
	alloc::{String, Vec, vec},
	imports::net::Request,
	prelude::*,
};
use serde_json::Value;

use crate::helpers::manga_url;

/// The site's server function that returns every series, used by its search box.
/// It's a Qwik symbol, which only changes if the site's code around it does.
const SERIES_LIST_QFUNC: &str = "KMZuBDU91sM";

/// Covers in the series list are paths on this host.
const IMAGE_CDN_URL: &str = "https://image2.ikigaimangas.cloud";

pub struct SearchEntry {
	slug: String,
	name: String,
	cover: Option<String>,
	/// The name and the other names, normalized for matching.
	terms: Vec<String>,
}

impl SearchEntry {
	pub fn matches(&self, query: &str) -> bool {
		self.terms.iter().any(|term| term.contains(query))
	}

	pub fn to_manga(&self, base_url: &str) -> Manga {
		Manga {
			key: self.slug.clone(),
			title: self.name.clone(),
			cover: self.cover.clone(),
			url: Some(manga_url(base_url, &self.slug)),
			..Default::default()
		}
	}
}

/// Every cómic and manga of the site.
pub fn fetch_series_list(base_url: &str) -> Result<Vec<SearchEntry>> {
	let body = format!(r#"{{"_entry":"1","_objs":["\u0002_#s_{SERIES_LIST_QFUNC}",["0"]]}}"#);
	let response = Request::post(format!("{base_url}/?qfunc={SERIES_LIST_QFUNC}"))?
		.header("X-QRL", SERIES_LIST_QFUNC)
		.header("Content-Type", "application/qwik-json")
		.body(body)
		.send()?;
	let data = response.get_json_owned::<Value>()?;
	let objects = data
		.get("_objs")
		.and_then(Value::as_array)
		.ok_or_else(|| error!("Respuesta de búsqueda no válida"))?;
	Ok(objects
		.iter()
		.filter_map(|object| parse_entry(objects, object.as_object()?))
		.collect())
}

/// In the Qwik format every object is a map of keys to the base 36 index of
/// their value in `_objs`; arrays hold indexes too.
fn parse_entry(objects: &[Value], object: &serde_json::Map<String, Value>) -> Option<SearchEntry> {
	let field = |key: &str| {
		let index = usize::from_str_radix(object.get(key)?.as_str()?, 36).ok()?;
		objects.get(index)
	};
	// Novels can't be read here.
	if !matches!(
		field("type").and_then(Value::as_str),
		Some("comic" | "manga")
	) {
		return None;
	}
	let slug = field("slug")?.as_str()?;
	let name = field("name")?.as_str()?;

	let mut terms = vec![normalize(name)];
	if let Some(names) = field("other_names").and_then(Value::as_array) {
		terms.extend(names.iter().filter_map(|index| {
			let index = usize::from_str_radix(index.as_str()?, 36).ok()?;
			Some(normalize(objects.get(index)?.as_str()?))
		}));
	}
	let cover = field("cover")
		.and_then(Value::as_str)
		.filter(|cover| !cover.is_empty())
		.map(|cover| {
			if cover.starts_with("http") {
				cover.into()
			} else {
				format!("{IMAGE_CDN_URL}/{cover}")
			}
		});

	Some(SearchEntry {
		slug: slug.into(),
		name: name.into(),
		cover,
		terms,
	})
}

/// Lowercase without accents, so "Acción" matches "accion".
pub fn normalize(text: &str) -> String {
	text.chars()
		.flat_map(char::to_lowercase)
		.map(|c| match c {
			'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
			'é' | 'è' | 'ë' | 'ê' => 'e',
			'í' | 'ì' | 'ï' | 'î' => 'i',
			'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
			'ú' | 'ù' | 'ü' | 'û' => 'u',
			'ñ' => 'n',
			'ç' => 'c',
			c => c,
		})
		.collect()
}
