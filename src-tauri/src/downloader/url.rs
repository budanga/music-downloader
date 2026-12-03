//! YouTube link checks (the renderer has the same validation in src/shared/url.ts).

/// Whether the input is a YouTube / YouTube Music video or playlist link
pub fn is_valid_youtube_url(input: &str) -> bool {
    let with_scheme = if input.len() >= 7
        && (input[..7].eq_ignore_ascii_case("http://")
            || input.get(..8).is_some_and(|s| s.eq_ignore_ascii_case("https://")))
    {
        input.to_string()
    } else {
        format!("https://{input}")
    };
    let Ok(url) = url::Url::parse(&with_scheme) else {
        return false;
    };
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = ["www.", "m.", "music."]
        .iter()
        .find_map(|p| host.strip_prefix(p))
        .unwrap_or(host);

    let path = url.path();
    if host == "youtu.be" {
        return path.len() > 1;
    }
    if host != "youtube.com" {
        return false;
    }
    let has_param = |name: &str| url.query_pairs().any(|(k, _)| k == name);
    match path {
        "/watch" => has_param("v"),
        "/playlist" => has_param("list"),
        _ => ["/shorts/", "/embed/", "/v/"].iter().any(|prefix| {
            path.strip_prefix(prefix).is_some_and(|rest| {
                rest.chars().next().is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '-')
            })
        }),
    }
}

/// Whether the link points at a playlist (its tracks are downloaded one by one)
pub fn is_playlist_url(url: &str) -> bool {
    url.contains("?list=") || url.contains("&list=") || url.contains("/playlist?")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_links() {
        for ok in [
            "https://www.youtube.com/watch?v=abc",
            "youtube.com/watch?v=abc",
            "https://music.youtube.com/watch?v=abc&list=x",
            "https://m.youtube.com/playlist?list=PL1",
            "https://youtu.be/abc",
            "HTTPS://youtu.be/abc",
            "https://www.youtube.com/shorts/a_b-c",
            "https://youtube.com/embed/xyz",
        ] {
            assert!(is_valid_youtube_url(ok), "{ok}");
        }
    }

    #[test]
    fn invalid_links() {
        for bad in [
            "",
            "not a url",
            "https://youtu.be/",
            "https://www.youtube.com/watch",
            "https://www.youtube.com/playlist",
            "https://www.youtube.com/channel/abc",
            "https://vimeo.com/123",
            "https://evilyoutube.com/watch?v=abc",
        ] {
            assert!(!is_valid_youtube_url(bad), "{bad}");
        }
    }

    #[test]
    fn playlists() {
        assert!(is_playlist_url("https://www.youtube.com/playlist?list=PL1"));
        assert!(is_playlist_url("https://www.youtube.com/watch?v=a&list=PL1"));
        assert!(!is_playlist_url("https://www.youtube.com/watch?v=a"));
    }
}
