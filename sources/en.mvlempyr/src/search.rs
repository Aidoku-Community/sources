use crate::models::Novel;
use aidoku::{
	FilterValue,
	alloc::{String, Vec},
};
use core::cmp::Reverse;
use libm::log10f;

// In the order of the sort filter
const SORTS: [&str; 10] = [
	"",
	"name_asc",
	"name_desc",
	"chapters_desc",
	"chapters_asc",
	"top_rated",
	"most_reviewed",
	"weekly_ranking",
	"monthly_ranking",
	"all_time_ranking",
];

type Range = (Option<f32>, Option<f32>);

#[derive(Default, PartialEq)]
struct Terms {
	included: Vec<String>,
	excluded: Vec<String>,
	any: bool,
}

impl Terms {
	fn matches(&self, values: &[String]) -> bool {
		let listed = |term: &String| values.contains(term);
		!self.excluded.iter().any(listed)
			&& (self.included.is_empty()
				|| if self.any {
					self.included.iter().any(listed)
				} else {
					self.included.iter().all(listed)
				})
	}
}

#[derive(Default, PartialEq)]
pub struct Search {
	pub sort: &'static str,
	query: String,
	authors: Vec<String>,
	excluded_authors: Vec<String>,
	genres: Terms,
	tags: Terms,
	status: String,
	language: String,
	chapters: Range,
	years: Range,
}

impl Search {
	pub fn new(query: Option<String>, filters: Vec<FilterValue>) -> Self {
		let mut search = Self {
			query: query.unwrap_or_default().to_lowercase(),
			..Default::default()
		};
		for filter in filters {
			match filter {
				FilterValue::Text { id, value } => {
					let names = value
						.to_lowercase()
						.split(',')
						.map(str::trim)
						.filter(|name| !name.is_empty())
						.map(Into::into)
						.collect();
					match id.as_str() {
						"author" => search.authors = names,
						"author_exclude" => search.excluded_authors = names,
						_ => {}
					}
				}
				FilterValue::Sort { index, .. } => {
					search.sort = SORTS.get(index as usize).copied().unwrap_or_default();
				}
				FilterValue::Select { id, value } => match id.as_str() {
					"genre_match" => search.genres.any = value == "any",
					"tag_match" => search.tags.any = value == "any",
					"status" => search.status = value,
					"language" => search.language = value,
					_ => {}
				},
				FilterValue::MultiSelect {
					id,
					included,
					excluded,
				} => {
					let terms = match id.as_str() {
						"genres" => &mut search.genres,
						"tags" => &mut search.tags,
						_ => continue,
					};
					terms.included = included;
					terms.excluded = excluded;
				}
				FilterValue::Range { id, from, to } => match id.as_str() {
					"chapters" => search.chapters = (from, to),
					"year" => search.years = (from, to),
					_ => {}
				},
				_ => {}
			}
		}
		search
	}

	pub fn matches(&self, novel: &Novel) -> bool {
		let author = novel.author_name.to_lowercase();
		let name = novel.name.to_lowercase();
		let other_names = novel.associated_names.to_lowercase();
		let written_by = |names: &[String]| names.iter().any(|name| author.contains(name));
		self.query.split_whitespace().all(|word| {
			[&name, &author, &other_names]
				.iter()
				.any(|text| text.contains(word))
		}) && (self.authors.is_empty() || written_by(&self.authors))
			&& !written_by(&self.excluded_authors)
			&& self.genres.matches(&novel.genre)
			&& self.tags.matches(&novel.tags)
			&& (self.status.is_empty() || self.status == novel.status)
			&& (self.language.is_empty() || self.language == novel.language)
			&& within(Some(novel.total_chapters as f32), self.chapters)
			&& within(novel.year, self.years)
	}
}

fn within(value: Option<f32>, (from, to): Range) -> bool {
	from.is_none_or(|from| value.is_some_and(|value| value >= from))
		&& to.is_none_or(|to| value.is_some_and(|value| value <= to))
}

pub fn sort_novels(novels: &mut [&Novel], sort: &str) {
	// The site ranks a novel without a rank last
	let ranked = |rank: u32| (rank == 0, rank);
	// The site weighs the average by how many reviews it has
	let score = |novel: &Novel| novel.average_review * log10f(novel.total_reviews as f32 + 1.0);
	// Stable, so ties stay newest first
	match sort {
		"name_asc" => novels.sort_by_cached_key(|novel| novel.name.to_lowercase()),
		"name_desc" => novels.sort_by_cached_key(|novel| Reverse(novel.name.to_lowercase())),
		"chapters_desc" => novels.sort_by_key(|novel| Reverse(novel.total_chapters)),
		"chapters_asc" => novels.sort_by_key(|novel| novel.total_chapters),
		"top_rated" => novels.sort_by(|a, b| score(b).total_cmp(&score(a))),
		"most_reviewed" => novels.sort_by_key(|novel| Reverse(novel.total_reviews)),
		"weekly_ranking" => novels.sort_by_key(|novel| ranked(novel.weekly_rank)),
		"monthly_ranking" => novels.sort_by_key(|novel| ranked(novel.monthly_rank)),
		"all_time_ranking" => novels.sort_by_key(|novel| ranked(novel.rank)),
		_ => {}
	}
}
