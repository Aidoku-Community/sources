use crate::{BASE_URL, models::AccountResponse};
use aidoku::{Result, alloc::string::ToString, imports::net::Request, prelude::*};
use serde_json::json;

// The app keeps the session cookie
fn account_request(path: &str) -> Result<Request> {
	let response: AccountResponse =
		Request::get(format!("{BASE_URL}/api/account/csrf"))?.json_owned()?;
	let Some(token) = response.csrf else {
		bail!("Cyrisia didn't start a session");
	};
	Ok(Request::post(format!("{BASE_URL}/api/account/{path}"))?
		.header("x-csrf-token", &token)
		.header("Content-Type", "application/json"))
}

pub fn login(email: &str, password: &str) -> Result<bool> {
	let response: AccountResponse = account_request("login")?
		.body(json!({ "email": email.trim(), "password": password }).to_string())
		.json_owned()?;
	match response.error.as_deref() {
		None | Some("invalid_credentials") => Ok(response.ok),
		Some("rate_limited") => bail!("Too many attempts. Try again in a few minutes."),
		Some(error) => bail!("Cyrisia refused the login: {error}"),
	}
}

pub fn logout() -> Result<()> {
	account_request("logout")?.send()?;
	Ok(())
}
