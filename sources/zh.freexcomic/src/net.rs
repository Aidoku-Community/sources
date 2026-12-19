use crate::base_url;
use aidoku::{
	FilterValue, Result,
	alloc::string::ToString as _,
	helpers::uri::QueryParameters,
	imports::{html::Document, net::Request},
	prelude::*,
};
use core::fmt::{Display, Formatter, Result as FmtResult};

// Desktop layout has the pager and full tags
const USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15";

pub enum Url<'a> {
	BookList(QueryParameters),
	Search(&'a str),
	Update(i32),
	Rank,
	Book(&'a str),
	Chapter(&'a str),
}

impl Url<'_> {
	pub fn from_filters(filters: &[FilterValue], page: i32) -> Self {
		let mut query = QueryParameters::new();
		for filter in filters {
			if let FilterValue::Select { id, value } = filter
				&& !value.is_empty()
			{
				let name = match id.as_str() {
					"genre" => "tag",
					"area" => "area",
					"end" => "end",
					_ => continue,
				};
				query.push(name, Some(value));
			}
		}
		query.push("page", Some(&page.to_string()));
		Self::BookList(query)
	}

	pub fn html(&self) -> Result<Document> {
		let response = Request::get(self.to_string())?
			.header("User-Agent", USER_AGENT)
			.send()?;
		let status = response.status_code();
		if !(200..300).contains(&status) {
			bail!("The site answered with HTTP {status}");
		}
		Ok(response.get_html()?)
	}
}

impl Display for Url<'_> {
	fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
		let base_url = base_url();
		match self {
			Self::BookList(query) => write!(f, "{base_url}/booklist?{query}"),
			Self::Search(keyword) => {
				let mut query = QueryParameters::new();
				query.push("keyword", Some(keyword));
				write!(f, "{base_url}/search?{query}")
			}
			Self::Update(page) => write!(f, "{base_url}/update?page={page}"),
			Self::Rank => write!(f, "{base_url}/rank"),
			Self::Book(id) => write!(f, "{base_url}/book/{id}"),
			Self::Chapter(id) => write!(f, "{base_url}/chapter/{id}"),
		}
	}
}
