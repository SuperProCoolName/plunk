use std::{env, path::PathBuf};
use url::Url;

pub const BROWSERS: &[&str] = &[
    "Signed out",
    "Firefox",
    "Chrome",
    "Edge",
    "Brave",
    "Automatic",
];
pub const AUTOMATIC_BROWSER: usize = BROWSERS.len() - 1;

pub(crate) fn detected(excluded: Option<usize>) -> Option<usize> {
    let user = directories::BaseDirs::new()?;
    let home = user.home_dir();
    let profiles = if cfg!(windows) {
        let roaming = env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("AppData/Roaming"));
        let local = env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("AppData/Local"));
        [
            (1, roaming.join("Mozilla/Firefox/profiles.ini")),
            (
                4,
                local.join("BraveSoftware/Brave-Browser/User Data/Local State"),
            ),
            (2, local.join("Google/Chrome/User Data/Local State")),
            (3, local.join("Microsoft/Edge/User Data/Local State")),
        ]
    } else if cfg!(target_os = "macos") {
        let support = user.data_dir();
        [
            (1, support.join("Firefox/profiles.ini")),
            (4, support.join("BraveSoftware/Brave-Browser/Local State")),
            (2, support.join("Google/Chrome/Local State")),
            (3, support.join("Microsoft Edge/Local State")),
        ]
    } else {
        let firefox = [
            ".mozilla/firefox/profiles.ini",
            "snap/firefox/common/.mozilla/firefox/profiles.ini",
            ".var/app/org.mozilla.firefox/.mozilla/firefox/profiles.ini",
        ]
        .map(|relative| home.join(relative));
        if excluded != Some(1) && firefox.iter().any(|path| path.is_file()) {
            return Some(1);
        }
        let config = user.config_dir();
        [
            (1, config.join("mozilla/firefox/profiles.ini")),
            (4, config.join("BraveSoftware/Brave-Browser/Local State")),
            (2, config.join("google-chrome/Local State")),
            (3, config.join("microsoft-edge/Local State")),
        ]
    };
    profiles
        .into_iter()
        .find(|(browser, path)| Some(*browser) != excluded && path.is_file())
        .map(|(browser, _)| browser)
}

pub(crate) fn youtube(url: &Url) -> bool {
    let host = url.host_str().unwrap_or_default().trim_end_matches('.');
    [
        "youtube.com",
        "youtu.be",
        "youtube-nocookie.com",
        "youtube.googleapis.com",
        "youtubeeducation.com",
    ]
    .iter()
    .any(|domain| {
        host == *domain
            || host
                .strip_suffix(domain)
                .is_some_and(|prefix| prefix.ends_with('.'))
    })
}

pub(crate) fn cookie_problem(error: &str) -> bool {
    let error = error.to_ascii_lowercase();
    [
        "cookie database",
        "cookie store",
        "cookie file",
        "dpapi",
        "keyring",
        "decrypt",
        "cookies database",
    ]
    .iter()
    .any(|token| error.contains(token))
}

pub(crate) fn needs_sign_in(error: &str) -> bool {
    let error = error.to_ascii_lowercase();
    !cookie_problem(&error)
        && [
            "--cookies",
            "sign in",
            "log in",
            "login required",
            "login is required",
            "requires login",
            "members-only",
            "members only",
            "private video",
            "private account",
            "age-restricted",
            "age restricted",
            "confirm your age",
        ]
        .iter()
        .any(|token| error.contains(token))
}

pub(crate) fn retry_signed_out(error: &str) -> bool {
    if cookie_problem(error) {
        return true;
    }
    let error = error.to_ascii_lowercase();
    if [
        "timed out",
        "timeout",
        "connection",
        "network",
        "name resolution",
        "http error 404",
        "not found",
        "unsupported url",
        "removed",
        "deleted",
    ]
    .iter()
    .any(|token| error.contains(token))
    {
        return false;
    }
    [
        "http error 403",
        "http error 401",
        "reload the page",
        "page needs to be reloaded",
        "session expired",
        "expired session",
        "invalid cookie",
        "cookies are no longer valid",
        "cookies are invalid",
        "cookies are no longer",
        "cookies have expired",
    ]
    .iter()
    .any(|token| error.contains(token))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn youtube_uses_host_matching() {
        for url in [
            "https://youtu.be/id",
            "https://music.youtube.com/watch",
            "https://www.youtube-nocookie.com/embed/id",
        ] {
            assert!(youtube(&Url::parse(url).unwrap()));
        }
        for url in [
            "https://youtube.com.example.org",
            "https://notyoutube.com",
            "https://example.org/youtube.com",
        ] {
            assert!(!youtube(&Url::parse(url).unwrap()));
        }
    }

    #[test]
    fn retry_only_for_cookie_or_session_failures() {
        assert!(retry_signed_out(
            "ERROR: Could not copy Chrome cookie database"
        ));
        assert!(retry_signed_out("ERROR: HTTP Error 403: Forbidden"));
        assert!(!retry_signed_out("ERROR: Connection timed out"));
        assert!(!retry_signed_out("ERROR: This video is private. Sign in."));
        assert!(needs_sign_in(
            "ERROR: Sign in to confirm your age. Use --cookies-from-browser"
        ));
        assert!(!needs_sign_in(
            "ERROR: Could not find Firefox cookies database"
        ));
    }
}
