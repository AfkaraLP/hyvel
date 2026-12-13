//! Offline link sharing. Keep the spelling of everything we don't remove,
//! including repeated parameters, percent escapes, '+' and the fragment.
use iri_string::types::IriStr;

const TRACKERS: &[&str] = &[
    "fbclid", "gclid", "dclid", "msclkid", "mc_cid", "mc_eid", "igshid", "twclid", "ttclid",
    "gbraid", "wbraid", "srsltid", "gclsrc", "yclid", "_gl",
];

#[derive(serde::Serialize)]
pub struct Link {
    pub clean: String,
    pub embed: Option<String>,
}

/// One optional shortcut next to the original clipboard item.
pub(crate) fn shortcut(text: &str) -> Option<(&'static str, String)> {
    let Link { clean, embed } = parse(text, false)?;
    match embed {
        Some(url) => Some(("sharing.sh", url)),
        None => (clean != text).then_some(("Clean link", clean)),
    }
}

/// A share may have a title. The address bar and the clipboard must be just a URL.
pub fn parse(text: &str, shared: bool) -> Option<Link> {
    let url = if shared {
        let mut urls = text.split_whitespace().filter(|s| s.contains("://"));
        let one = urls.next()?;
        if urls.next().is_some() {
            return None;
        }
        one
    } else {
        text.trim()
    };
    let iri = IriStr::new(url).ok()?;
    let auth = iri.authority_components()?;
    let scheme = iri.scheme_str();
    if !(scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"))
        || auth.host().is_empty()
        || auth.userinfo().is_some()
        || url.contains(['\u{200e}', '\u{200f}'])
        || url.contains(|c| matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
    {
        return None;
    }
    let host = auth.host().to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    let path = iri.path_str();
    let yt = matches!(
        host,
        "youtube.com" | "m.youtube.com" | "music.youtube.com" | "youtu.be" | "youtube-nocookie.com"
    );
    let x = matches!(
        host,
        "x.com" | "twitter.com" | "mobile.twitter.com" | "mobile.x.com"
    );
    // Only offer the service on the original sites. Its offline parser builds
    // a short path from the post ID, time or media selection, never the raw URL.
    let supported = x || yt || matches!(host, "instagram.com" | "bsky.app");
    let mut preview = if supported && auth.port().is_none() {
        sharing_links::Link::parse(url)
    } else {
        None
    };
    let mut clean = url.split(['?', '#']).next()?.to_string();
    let mut sep = '?';
    // Shorts share the same video ID as the standard player. Keep playback
    // options and playlist position when using the regular watch page.
    if matches!(host, "youtube.com" | "m.youtube.com")
        && auth.port().is_none()
        && let Some(id) = path.strip_prefix("/shorts/")
        && id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        && !iri
            .query_str()
            .is_some_and(|q| q.split('&').any(|p| p.starts_with("v=")))
    {
        clean = format!("https://www.youtube.com/watch?v={id}");
        sep = '&';
    }
    if let Some(query) = iri.query_str() {
        let mut video_id_seen = path.trim_end_matches('/') != "/watch";
        for pair in query.split('&') {
            let name = pair.split('=').next()?.to_ascii_lowercase();
            let key = name.as_str();
            // The signature can cover the entire raw query.
            if matches!(
                key,
                "sig" | "signature" | "x-amz-signature" | "x-goog-signature"
            ) {
                return Some(Link {
                    clean: url.into(),
                    embed: None,
                });
            }
            // A video-only preview loses playlist positions and comments.
            // Ambiguous video IDs should also keep the original destination.
            if yt && (matches!(key, "list" | "index" | "lc" | "end") || key == "v" && video_id_seen)
            {
                preview = None;
            }
            video_id_seen |= key == "v";
            if key.starts_with("utm_")
                || TRACKERS.contains(&key)
                || yt && matches!(key, "si" | "feature" | "pp" | "ab_channel")
                || x && matches!(key, "ref_src" | "ref_url")
                || x && preview.is_some() && matches!(key, "s" | "t")
                || host == "instagram.com" && key == "igsh"
                || host == "open.spotify.com" && key == "si"
            {
                continue;
            }
            clean.push(sep);
            clean.push_str(pair);
            sep = '&';
        }
    }
    if let Some(fragment) = iri.fragment_str() {
        clean.push('#');
        clean.push_str(fragment);
    }
    let embed = preview.map(|p| format!("https://sharing.sh{}", p.share_path));
    Some(Link { clean, embed })
}

#[test]
fn shares_preserve_destinations_and_never_implicitly_use_a_proxy() {
    for case in include_str!("tests/data/links.tsv")
        .lines()
        .filter(|l| !l.starts_with('#'))
    {
        let mut cols = case.split('\t');
        let input = cols.next().unwrap();
        let link = parse(input, true);
        let clean = link.as_ref().map(|l| l.clean.as_str());
        let embed = link.as_ref().and_then(|l| l.embed.as_deref());
        assert_eq!((clean, embed), (cols.next(), cols.next()), "{input}");
        if let Some(url) = embed {
            let path = url.strip_prefix("https://sharing.sh").unwrap();
            assert_eq!(sharing_links::Link::parse(path).unwrap().share_path, path);
        }
    }
    assert!(shortcut("notes https://x.com/u/status/123").is_none());
}
