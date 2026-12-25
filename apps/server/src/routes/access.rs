use std::time::Duration;

use reqwest::Url;
use rocket::{
    get,
    http::{uri::Host, Status},
    response::Redirect,
};
use shared::http::HttpClientBuilder;

use crate::utils::error::{CustomError, Error};

/// Turn a Cloudflare Access login URL into its passkey management page.
/// `None` when the URL is anything other than an Access login page.
fn passkey_management_url(login_url: &str) -> Option<String> {
    let mut url = Url::parse(login_url).ok()?;
    let is_access = url.scheme() == "https"
        && url
            .host_str()
            .is_some_and(|host| host.ends_with(".cloudflareaccess.com"))
        && url.path().starts_with("/cdn-cgi/access/login/");
    if !is_access {
        return None;
    }
    url.query_pairs_mut()
        .append_pair("passkey_management", "true");
    Some(url.into())
}

/// Send the user to Cloudflare Access's passkey management page.
///
/// Access has no fixed address for it: the page is its login URL, signed and
/// valid for a few minutes, plus a flag. Requesting this app's own public
/// address without a session makes Access hand out a fresh one.
/// Not part of the OpenAPI surface (returns a redirect).
#[get("/access/passkeys")]
pub async fn manage_passkeys(host: &Host<'_>) -> Result<Redirect, Error> {
    let not_found = || {
        Error::Custom(CustomError {
            status: Status::NotFound,
            code: "NoAccess".to_string(),
            message: "Cloudflare Access is not in front of this address".to_string(),
        })
    };

    let client = HttpClientBuilder::get_reqwest_client_builder()
        .and_then(|builder| {
            builder
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(10))
                .build()
                .map_err(|e| shared::errors::Error::Network(e.to_string()))
        })
        .map_err(|_| Error::Internal)?;

    let response = client
        .get(format!("https://{host}/"))
        .send()
        .await
        .map_err(|_| not_found())?;

    response
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|location| location.to_str().ok())
        .and_then(passkey_management_url)
        .map(Redirect::to)
        .ok_or_else(not_found)
}

#[cfg(test)]
mod tests {
    use super::passkey_management_url;

    #[test]
    fn keeps_the_signed_login_query() {
        assert_eq!(
            passkey_management_url(
                "https://team.cloudflareaccess.com/cdn-cgi/access/login/music.example.com?kid=k&meta=a.b.c&redirect_url=%2F"
            )
            .as_deref(),
            Some("https://team.cloudflareaccess.com/cdn-cgi/access/login/music.example.com?kid=k&meta=a.b.c&redirect_url=%2F&passkey_management=true")
        );
    }

    #[test]
    fn rejects_redirects_to_anywhere_else() {
        for url in [
            "https://evil.example/cdn-cgi/access/login/x",
            "https://evilcloudflareaccess.com/cdn-cgi/access/login/x",
            "http://team.cloudflareaccess.com/cdn-cgi/access/login/x",
            "https://team.cloudflareaccess.com/other",
            "/relative",
        ] {
            assert_eq!(passkey_management_url(url), None, "{url}");
        }
    }
}
