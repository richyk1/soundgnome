use std::time::Duration;

use reqwest::Url;
use rocket::{
    get,
    http::{uri::Host, Status},
    response::Redirect,
};
use shared::http::HttpClientBuilder;

use crate::utils::error::{CustomError, Error};

/// Host suffix of every Cloudflare Access team domain.
const TEAM_DOMAIN: &str = ".cloudflareaccess.com";

/// Parse a redirect to a Cloudflare Access login page. `None` for anything else.
fn parse_login_url(location: &str) -> Option<Url> {
    let url = Url::parse(location).ok()?;
    let is_access = url.scheme() == "https"
        && url
            .host_str()
            .is_some_and(|host| host.ends_with(TEAM_DOMAIN))
        && url.path().starts_with("/cdn-cgi/access/login/");
    is_access.then_some(url)
}

/// Access has no fixed address for managing passkeys: the page is its login URL,
/// signed and valid for a few minutes, plus a flag.
fn passkey_management_url(mut login: Url) -> String {
    login
        .query_pairs_mut()
        .append_pair("passkey_management", "true");
    login.into()
}

/// Sign out of the team domain first, then of this app, then load the app.
///
/// Signing out of the app alone is not enough: the team domain keeps its own
/// session and would quietly sign the user back in.
fn logout_url(login: &Url, host: &str) -> Option<String> {
    let app = format!("https://{host}");
    let app_logout = Url::parse_with_params(
        &format!("{app}/cdn-cgi/access/logout"),
        [("returnTo", format!("{app}/"))],
    )
    .ok()?;
    let team = login.host_str()?;
    Url::parse_with_params(
        &format!("https://{team}/cdn-cgi/access/logout"),
        [("returnTo", app_logout.as_str())],
    )
    .ok()
    .map(Into::into)
}

/// Ask Access for a fresh login URL, by requesting this app's own public
/// address without a session.
async fn login_url(host: &Host<'_>) -> Result<Url, Error> {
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
        .and_then(parse_login_url)
        .ok_or_else(not_found)
}

/// Send the user to Cloudflare Access's passkey management page.
/// Not part of the OpenAPI surface (returns a redirect).
#[get("/access/passkeys")]
pub async fn manage_passkeys(host: &Host<'_>) -> Result<Redirect, Error> {
    Ok(Redirect::to(passkey_management_url(login_url(host).await?)))
}

/// End the Cloudflare Access session and show its login page.
/// Not part of the OpenAPI surface (returns a redirect).
#[get("/access/logout")]
pub async fn logout(host: &Host<'_>) -> Result<Redirect, Error> {
    logout_url(&login_url(host).await?, &host.to_string())
        .map(Redirect::to)
        .ok_or(Error::Internal)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOGIN: &str = "https://team.cloudflareaccess.com/cdn-cgi/access/login/music.example.com?kid=k&meta=a.b.c&redirect_url=%2F";

    #[test]
    fn passkey_page_keeps_the_signed_login_query() {
        assert_eq!(
            passkey_management_url(parse_login_url(LOGIN).unwrap()),
            format!("{LOGIN}&passkey_management=true")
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
            assert_eq!(parse_login_url(url), None, "{url}");
        }
    }

    #[test]
    fn logout_ends_the_team_session_before_the_app_session() {
        let login = parse_login_url(LOGIN).unwrap();
        let first = Url::parse(&logout_url(&login, "music.example.com").unwrap()).unwrap();
        assert_eq!(first.host_str(), Some("team.cloudflareaccess.com"));
        assert_eq!(first.path(), "/cdn-cgi/access/logout");

        let second = Url::parse(&first.query_pairs().next().unwrap().1).unwrap();
        assert_eq!(second.host_str(), Some("music.example.com"));
        assert_eq!(second.path(), "/cdn-cgi/access/logout");
        assert_eq!(
            second.query_pairs().next().unwrap().1,
            "https://music.example.com/"
        );
    }
}
