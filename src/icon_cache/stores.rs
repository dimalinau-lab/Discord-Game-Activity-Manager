use super::*;
use std::sync::LazyLock;

// Only titles shipped with the catalog or received directly from public detectable.
// Never use the merged catalog, which includes locally entered names and paths.
pub(super) fn public_title<'a>(id: &str, meta: Option<&'a AppIconMeta>) -> Option<&'a str> {
    static TITLES: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
        serde_json::from_str::<Vec<crate::db_sync::DbGame>>(crate::GAMES_DB_RAW)
            .unwrap_or_default()
            .into_iter()
            .map(|g| (g.id, g.name))
            .collect()
    });
    meta.and_then(|m| m.public_title.as_deref())
        .or_else(|| TITLES.get(id).map(String::as_str))
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 180)
}

fn title_key(title: &str) -> String {
    title
        .chars()
        .filter(|c| !matches!(c, '®' | '™'))
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn xbox_image(data: &serde_json::Value, title: &str) -> Option<String> {
    let key = title_key(title);
    data["Results"]
        .as_array()?
        .iter()
        .flat_map(|group| group["Products"].as_array().into_iter().flatten())
        .find_map(|game| {
            if game["Type"] != "Game" || title_key(game["Title"].as_str()?) != key {
                return None;
            }
            let path = game["Icon"]
                .as_str()?
                .trim_start_matches("https:")
                .strip_prefix("//store-images.s-microsoft.com/image/")?;
            if path.is_empty()
                || !path
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-/".contains(&c))
            {
                return None;
            }
            Some(format!(
                "https://store-images.s-microsoft.com/image/{path}?w=256&h=256"
            ))
        })
}

fn steam_image(data: &serde_json::Value, title: &str) -> Option<String> {
    let key = title_key(title);
    data["items"].as_array()?.iter().find_map(|game| {
        if game["type"] != "app" || title_key(game["name"].as_str()?) != key {
            return None;
        }
        let id = game["id"].as_u64()?;
        Some(format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{id}/header.jpg"
        ))
    })
}

fn lookup(req: ureq::Request, transient: &mut bool) -> Option<serde_json::Value> {
    use std::io::Read;
    match req.timeout(Duration::from_secs(5)).call() {
        Ok(r) => match serde_json::from_reader(r.into_reader().take(512 * 1024)) {
            Ok(data) => Some(data),
            Err(_) => {
                *transient = true;
                None
            }
        },
        Err(ureq::Error::Status(404, _)) => None,
        Err(_) => {
            *transient = true;
            None
        }
    }
}

pub(super) fn store_image(
    id: &str,
    meta: Option<&AppIconMeta>,
    transient: &mut bool,
) -> Option<String> {
    // Console-only releases with no distributor ID in the Discord catalog.
    let known=match id {
        "1442714855651152056"=>Some("https://cdn.dekudeals.com/images/749f8c6777786baa42c0bd618ebd764975fcaa26/w540.jpg"),
        "1442719019269619743"=>Some("https://image.api.playstation.com/vulcan/ap/rnd/202409/0423/676ad1cf942bffc436156922b52e8ec01a82b15a3881fe03.png?w=256"),
        "1442716546299592835"=>Some("https://image.api.playstation.com/vulcan/ap/rnd/202404/2122/6213b26bee00bf78284cd0821c9b0cacb9967d83c61dbcaa.png?w=256"),
        _=>None,
    };
    if let Some(url) = known {
        return Some(url.into());
    }
    let title = public_title(id, meta)?;
    let xbox =
        ureq::get("https://displaycatalog.mp.microsoft.com/v7.0/productfamilies/autosuggest")
            .query("market", "US")
            .query("languages", "en-US")
            .query("platform", "Windows.Xbox")
            .query("productFamilyNames", "Games")
            .query("query", title);
    if let Some(url) = lookup(xbox, transient).and_then(|d| xbox_image(&d, title)) {
        return Some(url);
    }
    if meta.is_some_and(|m| m.steam_id.is_some()) {
        return None;
    }
    let steam = ureq::get("https://store.steampowered.com/api/storesearch/")
        .query("l", "english")
        .query("cc", "US")
        .query("term", title);
    steam_image(&lookup(steam, transient)?, title)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn exact_public_games_only() {
        let mut data = json!({"Results":[{"Products":[{"Type":"Game","Title":"0 Degrees™","Icon":"//store-images.s-microsoft.com/image/apps.123"}]}]});
        assert!(xbox_image(&data, "0 degrees").is_some());
        assert!(xbox_image(&data, "0 degrees 2").is_none());
        data["Results"][0]["Products"][0]["Icon"] = json!("//example.org/image/test");
        assert!(xbox_image(&data, "0 degrees").is_none());
        let steam = json!({"items":[{"name":"test","type":"app","id":123}]});
        assert!(steam_image(&steam, "Test").unwrap().contains("/123/"));
        assert!(steam_image(&steam, "Test demo").is_none());
        assert_eq!(public_title("1442737721201393726", None), Some("0 Degrees"));
        let local: AppIconMeta = serde_json::from_value(json!({"public_title":"private"})).unwrap();
        assert_eq!(public_title("9999999999999999999", Some(&local)), None);
    }

    #[test]
    fn transient_lookup_failure_recovers_on_retry() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            for attempt in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                if attempt == 0 {
                    let resp = "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                    stream.write_all(resp.as_bytes()).unwrap();
                } else {
                    let body = r#"{"items":[{"name":"0 Degrees","type":"app","id":123}]}"#;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    stream.write_all(resp.as_bytes()).unwrap();
                }
            }
        });

        let url = format!("http://{addr}/search");
        let mut transient = false;
        assert!(lookup(ureq::get(&url), &mut transient).is_none());
        assert!(transient);

        let mut retry_transient = false;
        let data = lookup(ureq::get(&url), &mut retry_transient).expect("retry should parse JSON");
        assert!(!retry_transient);
        assert!(steam_image(&data, "0 Degrees").unwrap().contains("/123/"));

        server.join().unwrap();
    }
}
