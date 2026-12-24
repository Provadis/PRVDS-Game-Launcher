//! Cover art and metadata.
//!
//! Official store art comes first, so a game looks the way its store shows it:
//! 1. Steam CDN and Steam store API for Steam games (no key needed),
//! 2. the Epic launcher's own catalog cache for Epic games (local, no key),
//! 3. Steam again for games from other launchers that are also on Steam,
//!    found by exact name (no key),
//! 4. IGDB (Twitch client id + secret): official box art, plus metadata,
//! 5. SteamGridDB (API key): community art for everything else.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;
use std::sync::{Mutex, RwLock};
use std::time::Duration;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::epic::EpicPaths;
use crate::error::{Error, Result};
use crate::model::{Game, Platform};
use crate::util::{normalize_name, now};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtworkKeys {
    pub steamgriddb: Option<String>,
    pub igdb_client_id: Option<String>,
    pub igdb_client_secret: Option<String>,
}

impl ArtworkKeys {
    /// These keys with the changes in `new`: what is `None` there stays, what
    /// is empty is removed.
    pub fn with(self, new: ArtworkKeys) -> ArtworkKeys {
        let pick = |old, new: Option<String>| match new {
            Some(new) => Some(new.trim().to_string()).filter(|k| !k.is_empty()),
            None => old,
        };
        ArtworkKeys {
            steamgriddb: pick(self.steamgriddb, new.steamgriddb),
            igdb_client_id: pick(self.igdb_client_id, new.igdb_client_id),
            igdb_client_secret: pick(self.igdb_client_secret, new.igdb_client_secret),
        }
    }
}

/// What a service says about its key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum KeyCheck {
    Valid,
    Invalid,
    /// IGDB needs both client id and secret.
    Incomplete,
    /// No answer, or one that says nothing about the key.
    Unreachable,
}

/// `None` for services without a key.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct KeyChecks {
    pub steamgriddb: Option<KeyCheck>,
    pub igdb: Option<KeyCheck>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArtKind {
    Cover,
    Hero,
}

impl ArtKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cover => "cover",
            Self::Hero => "hero",
        }
    }
}

/// Result of [`ArtClient::fetch`].
pub enum Fetched {
    /// Still the image the given ETag belongs to.
    Unchanged,
    Image {
        bytes: Vec<u8>,
        etag: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtOption {
    pub url: String,
    pub thumb: String,
    pub source: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Metadata {
    pub genre: Option<String>,
    pub release_year: Option<i32>,
    pub developer: Option<String>,
    pub summary: Option<String>,
}

pub struct ArtClient {
    http: reqwest::blocking::Client,
    keys: RwLock<ArtworkKeys>,
    igdb_token: Mutex<Option<(String, i64)>>,
    /// Services that rejected their key, so the log says it only once.
    rejected: Mutex<HashSet<&'static str>>,
    /// Epic catalog images by catalog item id, with the cache files' mtimes.
    epic_catalog: Mutex<Option<(Vec<Option<SystemTime>>, EpicCatalog)>>,
}

/// Key images per catalog item id, and per namespace as a fallback.
#[derive(Debug, Default, Clone)]
pub struct EpicCatalog {
    by_id: HashMap<String, Vec<(String, String)>>,
    by_namespace: HashMap<String, Vec<(String, String)>>,
}

impl EpicCatalog {
    /// Adds what only `other` has.
    fn or(mut self, other: Self) -> Self {
        for (k, v) in other.by_id {
            self.by_id.entry(k).or_insert(v);
        }
        for (k, v) in other.by_namespace {
            self.by_namespace.entry(k).or_insert(v);
        }
        self
    }
}

const SGDB: &str = "https://www.steamgriddb.com/api/v2";

/// Largest image that is loaded, whether from a service or from the user.
pub const MAX_IMAGE_BYTES: u64 = 25 * 1024 * 1024;

/// Reads an image, but never more than [`MAX_IMAGE_BYTES`]. `announced` is the
/// size the source claims, if any.
pub fn read_image(source: impl Read, announced: Option<u64>) -> Result<Vec<u8>> {
    let too_large = || Error::Other("Das Bild ist größer als 25 MB".into());
    if announced.is_some_and(|n| n > MAX_IMAGE_BYTES) {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    source
        .take(MAX_IMAGE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| Error::Other(e.to_string()))?;
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err(too_large());
    }
    Ok(bytes)
}

/// File extension for an image, going by its content. Refuses anything that
/// is not an image the app can show.
pub fn image_extension(bytes: &[u8]) -> Result<&'static str> {
    use image::ImageFormat::{Gif, Jpeg, Png, WebP};
    match image::guess_format(bytes) {
        Ok(Png) => Ok("png"),
        Ok(Jpeg) => Ok("jpg"),
        Ok(WebP) => Ok("webp"),
        Ok(Gif) => Ok("gif"),
        _ => Err(Error::Other(
            "Bitte eine Bilddatei wählen (PNG, JPG, WEBP)".into(),
        )),
    }
}

/// Where the services keep their images. The interface may only show images
/// from here (`img-src` in `tauri.conf.json`), and only these can be picked.
const IMAGE_HOSTS: [&str; 6] = [
    "*.steamstatic.com",
    "*.epicgames.com",
    "*.unrealengine.com",
    "epicgames-download1.akamaized.net",
    "images.igdb.com",
    "*.steamgriddb.com",
];

/// Whether an image comes from one of the services.
pub fn is_service_image(url: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(url) else {
        return false;
    };
    let known = |host: &str| {
        IMAGE_HOSTS.iter().any(|h| match h.strip_prefix('*') {
            Some(domain) => host.ends_with(domain),
            None => host == *h,
        })
    };
    url.scheme() == "https" && url.host_str().is_some_and(known)
}

impl ArtClient {
    pub fn new(keys: ArtworkKeys) -> Self {
        let http = reqwest::blocking::Client::builder()
            .user_agent(concat!("PRVDS-Game-Launcher/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(20))
            .build()
            .expect("http client");
        Self {
            http,
            keys: RwLock::new(keys),
            igdb_token: Mutex::new(None),
            rejected: Mutex::default(),
            epic_catalog: Mutex::new(None),
        }
    }

    pub fn set_keys(&self, keys: ArtworkKeys) {
        *self.keys.write().unwrap() = keys;
        *self.igdb_token.lock().unwrap() = None;
        self.rejected.lock().unwrap().clear();
    }

    /// Asks each service with a key whether it accepts it.
    pub fn check_keys(&self) -> KeyChecks {
        let keys = self.keys();
        let steamgriddb = keys.steamgriddb.map(|key| {
            let answer = self.sgdb_get(&key, "/search/autocomplete/portal");
            key_check(&self.noted("SteamGridDB", answer))
        });
        let igdb = match (keys.igdb_client_id, keys.igdb_client_secret) {
            (None, None) => None,
            (Some(id), Some(secret)) => {
                let answer = self.igdb_token(&id, &secret);
                Some(key_check(&self.noted("IGDB", answer)))
            }
            _ => Some(KeyCheck::Incomplete),
        };
        KeyChecks { steamgriddb, igdb }
    }

    /// Notes in the log if a service rejected its key.
    fn noted<T>(&self, service: &'static str, answer: Result<T>) -> Result<T> {
        if key_check(&answer) == KeyCheck::Invalid && self.rejected.lock().unwrap().insert(service)
        {
            log::warn!("{service} lehnt den API-Key ab");
        }
        answer
    }

    fn keys(&self) -> ArtworkKeys {
        self.keys.read().unwrap().clone()
    }

    fn steam_id(game: &Game) -> Option<&str> {
        (game.store() == Platform::Steam)
            .then_some(game.platform_id.as_deref())
            .flatten()
    }

    /// Official store art: Steam for Steam games, the Epic catalog for Epic
    /// games, and Steam by exact name for games from other launchers.
    /// `all` = false stops at the first hit.
    fn official(&self, game: &Game, kind: ArtKind, all: bool) -> Vec<ArtOption> {
        let mut out = Vec::new();
        let steam = |appid: &str, out: &mut Vec<ArtOption>| {
            if let Some(url) = self
                .steam_urls(appid, kind)
                .into_iter()
                .find(|u| self.exists(u))
            {
                out.push(ArtOption {
                    thumb: url.clone(),
                    url,
                    source: "Steam".into(),
                });
            }
        };
        if let Some(appid) = Self::steam_id(game) {
            steam(appid, &mut out);
            return out;
        }
        if game.store() == Platform::Epic {
            out.extend(self.epic_art(game, kind));
            if !all && !out.is_empty() {
                out.truncate(1);
                return out;
            }
        }
        if let Some(appid) = self.steam_appid_by_name(&game.name) {
            steam(&appid, &mut out);
        }
        out
    }

    /// All cover or hero options for the picker, best first.
    pub fn options(&self, game: &Game, kind: ArtKind) -> Vec<ArtOption> {
        let mut out = self.official(game, kind, true);
        out.extend(self.igdb_art(game, kind).unwrap_or_default());
        out.extend(self.sgdb_options(game, kind).unwrap_or_default());
        let mut seen = std::collections::HashSet::new();
        out.retain(|o| is_service_image(&o.url) && seen.insert(o.url.clone()));
        out
    }

    pub fn best(&self, game: &Game, kind: ArtKind) -> Option<ArtOption> {
        if let Some(o) = self.official(game, kind, false).into_iter().next() {
            return Some(o);
        }
        // IGDB has the publisher's box art; its hero images are often
        // screenshots, so for heroes SteamGridDB goes first.
        let igdb = || {
            self.igdb_art(game, kind)
                .ok()
                .and_then(|v| v.into_iter().next())
        };
        let sgdb = || {
            self.sgdb_options(game, kind)
                .ok()
                .and_then(|v| v.into_iter().next())
        };
        match kind {
            ArtKind::Cover => igdb().or_else(sgdb),
            ArtKind::Hero => sgdb().or_else(igdb),
        }
    }

    /// Like [`Self::best`], but without SteamGridDB: its order follows the
    /// votes, so a different first hit there doesn't mean the game's art changed.
    pub fn best_from_store(&self, game: &Game, kind: ArtKind) -> Option<ArtOption> {
        self.official(game, kind, false)
            .into_iter()
            .next()
            .or_else(|| self.igdb_art(game, kind).ok()?.into_iter().next())
    }

    /// Whether Steam's API answers, so a check while offline can be put off.
    pub fn online(&self) -> bool {
        self.http
            .get("https://api.steampowered.com/ISteamWebAPIUtil/GetServerInfo/v1/")
            .send()
            .is_ok_and(|r| r.status().is_success())
    }

    // ---- Epic -----------------------------------------------------------------

    fn epic_art(&self, game: &Game, kind: ArtKind) -> Vec<ArtOption> {
        let Some(id) = game.platform_id.as_deref() else {
            return vec![];
        };
        let Some(catalog) = self.epic_catalog() else {
            return vec![];
        };
        epic_images(&catalog, id, kind)
            .into_iter()
            .map(|url| ArtOption {
                thumb: url.clone(),
                url,
                source: "Epic".into(),
            })
            .collect()
    }

    /// The Epic launchers' catalog caches, re-read when a file changes.
    fn epic_catalog(&self) -> Option<EpicCatalog> {
        let paths = EpicPaths::system().catalogs();
        let mtimes: Vec<_> = paths
            .iter()
            .map(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok())
            .collect();
        let mut guard = self.epic_catalog.lock().unwrap();
        if let Some((t, c)) = guard.as_ref()
            && *t == mtimes
        {
            return Some(c.clone());
        }
        let catalog = paths
            .iter()
            .filter_map(|p| parse_epic_catalog(&std::fs::read(p).ok()?))
            .reduce(EpicCatalog::or)?;
        *guard = Some((mtimes, catalog.clone()));
        Some(catalog)
    }

    // ---- Steam ------------------------------------------------------------------

    /// The Steam app with exactly this name, if the game is also on Steam.
    fn steam_appid_by_name(&self, name: &str) -> Option<String> {
        let v: Value = self
            .http
            .get("https://store.steampowered.com/api/storesearch/")
            .query(&[("term", name), ("l", "german"), ("cc", "DE")])
            .send()
            .ok()?
            .error_for_status()
            .ok()?
            .json()
            .ok()?;
        pick_steam_search(&v, name)
    }

    /// Candidate Steam image URLs, best first: the real asset paths from the
    /// store API (newer games keep their art under a hashed folder), then the
    /// classic fixed paths.
    fn steam_urls(&self, appid: &str, kind: ArtKind) -> Vec<String> {
        let mut urls = self
            .steam_store_item(appid)
            .map(|item| store_asset_urls(&item, kind))
            .unwrap_or_default();
        for u in steam_cdn_urls(appid, kind) {
            if !urls.contains(&u) {
                urls.push(u);
            }
        }
        urls
    }

    /// The store item (with asset paths) from Steam's public store API.
    fn steam_store_item(&self, appid: &str) -> Option<Value> {
        let id: u64 = appid.parse().ok()?;
        let input = serde_json::json!({
            "ids": [{ "appid": id }],
            "context": { "language": "german", "country_code": "DE" },
            "data_request": { "include_assets": true }
        });
        let v: Value = self
            .http
            .get("https://api.steampowered.com/IStoreBrowseService/GetItems/v1/")
            .query(&[("input_json", input.to_string())])
            .send()
            .ok()?
            .error_for_status()
            .ok()?
            .json()
            .ok()?;
        v["response"]["store_items"]
            .as_array()?
            .iter()
            .find(|i| i["appid"].as_u64() == Some(id))
            .cloned()
    }

    fn exists(&self, url: &str) -> bool {
        self.http
            .head(url)
            .send()
            .map(|r| r.status().is_success())
            .unwrap_or(false)
    }

    // ---- SteamGridDB --------------------------------------------------------

    fn sgdb_get(&self, key: &str, path: &str) -> Result<Value> {
        let v: Value = self
            .http
            .get(format!("{SGDB}{path}"))
            .bearer_auth(key)
            .send()?
            .error_for_status()?
            .json()?;
        Ok(v)
    }

    fn sgdb_game_id(&self, key: &str, game: &Game) -> Result<Option<i64>> {
        if let Some(appid) = Self::steam_id(game)
            && let Ok(v) = self.sgdb_get(key, &format!("/games/steam/{appid}"))
            && let Some(id) = v["data"]["id"].as_i64()
        {
            return Ok(Some(id));
        }
        let term =
            percent_encoding::utf8_percent_encode(&game.name, percent_encoding::NON_ALPHANUMERIC)
                .to_string();
        let v = self.sgdb_get(key, &format!("/search/autocomplete/{term}"))?;
        Ok(pick_sgdb_game(&v, &game.name))
    }

    fn sgdb_options(&self, game: &Game, kind: ArtKind) -> Result<Vec<ArtOption>> {
        self.noted("SteamGridDB", self.sgdb_search(game, kind))
    }

    fn sgdb_search(&self, game: &Game, kind: ArtKind) -> Result<Vec<ArtOption>> {
        let Some(key) = self.keys().steamgriddb.filter(|k| !k.trim().is_empty()) else {
            return Ok(vec![]);
        };
        let Some(id) = self.sgdb_game_id(&key, game)? else {
            return Ok(vec![]);
        };
        let path = match kind {
            ArtKind::Cover => format!(
                "/grids/game/{id}?dimensions=600x900,342x482,660x930&types=static&nsfw=false&humor=false"
            ),
            ArtKind::Hero => format!("/heroes/game/{id}?types=static&nsfw=false&humor=false"),
        };
        let v = self.sgdb_get(&key, &path)?;
        Ok(parse_sgdb_images(&v))
    }

    // ---- IGDB ---------------------------------------------------------------

    fn igdb_token(&self, id: &str, secret: &str) -> Result<String> {
        let mut guard = self.igdb_token.lock().unwrap();
        if let Some((tok, exp)) = guard.as_ref()
            && *exp > now() + 60
        {
            return Ok(tok.clone());
        }
        let v: Value = self
            .http
            .post("https://id.twitch.tv/oauth2/token")
            .query(&[
                ("client_id", id),
                ("client_secret", secret),
                ("grant_type", "client_credentials"),
            ])
            .send()?
            .error_for_status()?
            .json()?;
        let tok = v["access_token"]
            .as_str()
            .ok_or_else(|| Error::Other("IGDB: kein Token".into()))?
            .to_string();
        let exp = now() + v["expires_in"].as_i64().unwrap_or(3600);
        *guard = Some((tok.clone(), exp));
        Ok(tok)
    }

    fn igdb_game(&self, game: &Game) -> Result<Option<Value>> {
        self.noted("IGDB", self.igdb_search(game))
    }

    fn igdb_search(&self, game: &Game) -> Result<Option<Value>> {
        let keys = self.keys();
        let (Some(id), Some(secret)) = (
            keys.igdb_client_id.filter(|s| !s.trim().is_empty()),
            keys.igdb_client_secret.filter(|s| !s.trim().is_empty()),
        ) else {
            return Ok(None);
        };
        let token = self.igdb_token(&id, &secret)?;
        let name = game.name.replace('"', "");
        let body = format!(
            "search \"{name}\"; fields name,first_release_date,genres.name,cover.image_id,artworks.image_id,\
             involved_companies.company.name,involved_companies.developer,summary; limit 10;"
        );
        let v: Value = self
            .http
            .post("https://api.igdb.com/v4/games")
            .header("Client-ID", id)
            .bearer_auth(token)
            .body(body)
            .send()?
            .error_for_status()?
            .json()?;
        Ok(pick_igdb_game(&v, &game.name))
    }

    fn igdb_art(&self, game: &Game, kind: ArtKind) -> Result<Vec<ArtOption>> {
        let Some(g) = self.igdb_game(game)? else {
            return Ok(vec![]);
        };
        Ok(igdb_images(&g, kind))
    }

    // ---- Metadata -------------------------------------------------------------

    pub fn metadata(&self, game: &Game) -> Option<Metadata> {
        let appid = Self::steam_id(game)
            .map(str::to_string)
            .or_else(|| self.steam_appid_by_name(&game.name));
        if let Some(appid) = appid.as_deref() {
            let url =
                format!("https://store.steampowered.com/api/appdetails?appids={appid}&l=german");
            if let Ok(v) = self.http.get(url).send().and_then(|r| r.json::<Value>())
                && let Some(m) = parse_steam_appdetails(&v, appid)
            {
                return Some(m);
            }
        }
        self.igdb_game(game)
            .ok()
            .flatten()
            .map(|g| igdb_metadata(&g))
    }

    /// Downloads an image. With the `etag` of an earlier download the server
    /// can answer that nothing changed instead of sending it again.
    pub fn fetch(&self, url: &str, etag: Option<&str>) -> Result<Fetched> {
        use reqwest::{StatusCode, header};
        let mut req = self.http.get(url);
        if let Some(etag) = etag {
            req = req.header(header::IF_NONE_MATCH, etag);
        }
        let mut resp = req.send()?.error_for_status()?;
        if etag.is_some() && resp.status() == StatusCode::NOT_MODIFIED {
            return Ok(Fetched::Unchanged);
        }
        let header = |name| resp.headers().get(name).and_then(|v| v.to_str().ok());
        let is_image = header(header::CONTENT_TYPE)
            .is_none_or(|ct| ct.starts_with("image/") || ct == "application/octet-stream");
        if !is_image {
            return Err(Error::Other(format!("Kein Bild: {url}")));
        }
        let etag = header(header::ETAG).map(str::to_string);
        let announced = resp.content_length();
        Ok(Fetched::Image {
            bytes: read_image(&mut resp, announced)?,
            etag,
        })
    }
}

/// What an answer says about the key it was asked with. Twitch, where IGDB
/// signs in, answers 400 or 403 to a wrong id or secret.
fn key_check<T>(answer: &Result<T>) -> KeyCheck {
    match answer {
        Ok(_) => KeyCheck::Valid,
        Err(Error::Http(e)) if matches!(e.status().map(|s| s.as_u16()), Some(400 | 401 | 403)) => {
            KeyCheck::Invalid
        }
        Err(_) => KeyCheck::Unreachable,
    }
}

/// Whether two image files show the same picture, regardless of format,
/// compression and resolution. A badge or line of text added to a cover
/// counts as a difference.
pub fn same_picture(a: &[u8], b: &[u8]) -> bool {
    /// Average colours of a grid of this many cells per side are compared.
    const GRID: u32 = 48;
    /// Compression moves a cell's average by a few steps of 255 at most.
    const TOLERANCE: u8 = 16;
    if a == b {
        return true;
    }
    let (Ok(a), Ok(b)) = (image::load_from_memory(a), image::load_from_memory(b)) else {
        return false;
    };
    let ratio = |i: &image::DynamicImage| f64::from(i.width()) / f64::from(i.height());
    if (ratio(&a) / ratio(&b) - 1.0).abs() > 0.02 {
        return false;
    }
    let grid = |i: &image::DynamicImage| i.thumbnail_exact(GRID, GRID).to_rgb8();
    grid(&a)
        .iter()
        .zip(grid(&b).iter())
        .all(|(x, y)| x.abs_diff(*y) <= TOLERANCE)
}

/// Scales down an already stored image in place if it is larger than
/// needed (covers saved before downscaling existed). Returns whether it
/// changed.
pub fn shrink_file(path: &Path, kind: ArtKind) -> bool {
    let (max_w, max_h) = max_size(kind);
    match image::image_dimensions(path) {
        Ok((w, h)) if w > max_w || h > max_h => {}
        _ => return false,
    }
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    match fit_image(&bytes, path, kind) {
        Some(out) => std::fs::write(path, out).is_ok(),
        None => false,
    }
}

/// Largest stored size: covers are shown at most ~300 px wide, so twice
/// that stays sharp on high-DPI screens. Heroes are the big background of
/// a game's page and keep their full resolution up to 4K.
fn max_size(kind: ArtKind) -> (u32, u32) {
    match kind {
        ArtKind::Cover => (600, 900),
        ArtKind::Hero => (3840, 2160),
    }
}

/// Scales an image down when it is larger than needed. The webview shrinks
/// very large images (Epic's box art is 1200×1600 and more) poorly, and
/// they look grainy at cover size; a clean downscale here avoids that.
/// Returns the re-encoded bytes in the format `dest` asks for, or `None`
/// to keep the original (small enough, or not decodable, like GIFs).
pub fn fit_image(bytes: &[u8], dest: &Path, kind: ArtKind) -> Option<Vec<u8>> {
    use image::ImageFormat;
    let (max_w, max_h) = max_size(kind);
    let img = image::load_from_memory(bytes).ok()?;
    if img.width() <= max_w && img.height() <= max_h {
        return None;
    }
    let img = img.resize(max_w, max_h, image::imageops::FilterType::Lanczos3);
    let format = ImageFormat::from_path(dest).ok()?;
    let mut out = std::io::Cursor::new(Vec::new());
    match format {
        ImageFormat::Jpeg => {
            let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90);
            img.to_rgb8().write_with_encoder(enc).ok()?;
        }
        ImageFormat::Png | ImageFormat::WebP => img.write_to(&mut out, format).ok()?,
        _ => return None,
    }
    Some(out.into_inner())
}

/// Reads `catcache.bin`: base64 of a JSON array of catalog items, each with
/// `id`, `namespace` and `keyImages: [{type, url}]`. The rewritten launcher's
/// `catalog-cache.json` has the same items as `{items: {<id>: {item}}}`.
pub fn parse_epic_catalog(bytes: &[u8]) -> Option<EpicCatalog> {
    use base64::Engine;
    let text: Vec<u8> = bytes
        .iter()
        .copied()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    let json = base64::engine::general_purpose::STANDARD
        .decode(&text)
        .ok()
        .unwrap_or_else(|| bytes.to_vec());
    let items: Vec<Value> = match serde_json::from_slice(&json).ok()? {
        Value::Array(items) => items,
        Value::Object(mut root) => match root.remove("items")? {
            Value::Object(items) => items
                .into_iter()
                .map(|(_, mut entry)| entry["item"].take())
                .collect(),
            _ => return None,
        },
        _ => return None,
    };
    let mut catalog = EpicCatalog::default();
    for item in items {
        let images: Vec<(String, String)> = item["keyImages"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|i| {
                        Some((
                            i["type"].as_str()?.to_string(),
                            i["url"].as_str()?.to_string(),
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default();
        if images.is_empty() {
            continue;
        }
        if let Some(ns) = item["namespace"].as_str() {
            catalog
                .by_namespace
                .entry(ns.to_string())
                .or_insert_with(|| images.clone());
        }
        if let Some(id) = item["id"].as_str() {
            catalog.by_id.insert(id.to_string(), images);
        }
    }
    Some(catalog)
}

/// Image URLs for an Epic game (`namespace:catalogItemId:appName`), best first.
pub fn epic_images(catalog: &EpicCatalog, platform_id: &str, kind: ArtKind) -> Vec<String> {
    let mut parts = platform_id.split(':');
    let (ns, id) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let Some(images) = catalog
        .by_id
        .get(id)
        .or_else(|| catalog.by_namespace.get(ns))
    else {
        return vec![];
    };
    let wanted: &[&str] = match kind {
        ArtKind::Cover => &["DieselGameBoxTall", "OfferImageTall", "Thumbnail"],
        ArtKind::Hero => &["DieselGameBox", "OfferImageWide", "DieselStoreFrontWide"],
    };
    wanted
        .iter()
        .filter_map(|w| images.iter().find(|(t, _)| t == w))
        .map(|(_, u)| u.clone())
        .collect()
}

/// The app id of the store search hit whose name matches exactly.
pub fn pick_steam_search(v: &Value, name: &str) -> Option<String> {
    let want = normalize_name(name);
    v["items"]
        .as_array()?
        .iter()
        .find(|i| {
            i["name"]
                .as_str()
                .is_some_and(|n| normalize_name(n) == want)
        })
        .and_then(|i| i["id"].as_u64())
        .map(|id| id.to_string())
}

const STEAM_ASSET_BASE: &str = "https://shared.steamstatic.com/store_item_assets/";

/// Image URLs from a `IStoreBrowseService/GetItems` store item, best first.
/// `assets.asset_url_format` looks like `steam/apps/<id>/<hash>/${FILENAME}?t=…`.
pub fn store_asset_urls(item: &Value, kind: ArtKind) -> Vec<String> {
    let assets = &item["assets"];
    let Some(format) = assets["asset_url_format"].as_str() else {
        return vec![];
    };
    let fields: &[&str] = match kind {
        ArtKind::Cover => &["library_capsule_2x", "library_capsule"],
        ArtKind::Hero => &["library_hero_2x", "library_hero"],
    };
    fields
        .iter()
        .filter_map(|f| assets[*f].as_str())
        .filter(|file| !file.is_empty())
        .map(|file| format!("{STEAM_ASSET_BASE}{}", format.replace("${FILENAME}", file)))
        .collect()
}

pub fn steam_cdn_urls(appid: &str, kind: ArtKind) -> Vec<String> {
    let file = match kind {
        ArtKind::Cover => "library_600x900_2x.jpg",
        ArtKind::Hero => "library_hero.jpg",
    };
    vec![
        format!("https://shared.steamstatic.com/store_item_assets/steam/apps/{appid}/{file}"),
        format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{appid}/{file}"),
    ]
}

fn pick_sgdb_game(v: &Value, name: &str) -> Option<i64> {
    let list = v["data"].as_array()?;
    let wanted = normalize_name(name);
    list.iter()
        .find(|g| {
            g["name"]
                .as_str()
                .is_some_and(|n| normalize_name(n) == wanted)
        })
        .or_else(|| {
            list.iter()
                .map(|g| {
                    (
                        g,
                        strsim::jaro_winkler(
                            &wanted,
                            &normalize_name(g["name"].as_str().unwrap_or("")),
                        ),
                    )
                })
                .filter(|(_, s)| *s > 0.85)
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(g, _)| g)
        })
        .and_then(|g| g["id"].as_i64())
}

fn parse_sgdb_images(v: &Value) -> Vec<ArtOption> {
    v["data"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|i| {
                    Some(ArtOption {
                        url: i["url"].as_str()?.to_string(),
                        thumb: i["thumb"].as_str().or(i["url"].as_str())?.to_string(),
                        source: "SteamGridDB".into(),
                    })
                })
                .take(24)
                .collect()
        })
        .unwrap_or_default()
}

fn pick_igdb_game(v: &Value, name: &str) -> Option<Value> {
    let list = v.as_array()?;
    let wanted = normalize_name(name);
    list.iter()
        .find(|g| {
            g["name"]
                .as_str()
                .is_some_and(|n| normalize_name(n) == wanted)
        })
        .or_else(|| {
            list.iter()
                .map(|g| {
                    (
                        g,
                        strsim::jaro_winkler(
                            &wanted,
                            &normalize_name(g["name"].as_str().unwrap_or("")),
                        ),
                    )
                })
                .filter(|(_, s)| *s > 0.85)
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(g, _)| g)
        })
        .cloned()
}

fn igdb_images(g: &Value, kind: ArtKind) -> Vec<ArtOption> {
    let img = |size: &str, id: &str| {
        format!("https://images.igdb.com/igdb/image/upload/t_{size}/{id}.jpg")
    };
    match kind {
        ArtKind::Cover => g["cover"]["image_id"]
            .as_str()
            .map(|id| ArtOption {
                url: img("cover_big_2x", id),
                thumb: img("cover_big", id),
                source: "IGDB".into(),
            })
            .into_iter()
            .collect(),
        ArtKind::Hero => g["artworks"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x["image_id"].as_str())
                    .map(|id| ArtOption {
                        url: img("1080p", id),
                        thumb: img("screenshot_med", id),
                        source: "IGDB".into(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

fn year_from_unix(ts: i64) -> i32 {
    // Days since epoch → civil year (Howard Hinnant's algorithm).
    let z = ts.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }) as i32
}

fn igdb_metadata(g: &Value) -> Metadata {
    let genres: Vec<&str> = g["genres"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| x["name"].as_str()).collect())
        .unwrap_or_default();
    let developer = g["involved_companies"].as_array().and_then(|a| {
        a.iter()
            .find(|c| c["developer"].as_bool() == Some(true))
            .and_then(|c| c["company"]["name"].as_str())
            .map(str::to_string)
    });
    Metadata {
        genre: (!genres.is_empty()).then(|| genres.join(", ")),
        release_year: g["first_release_date"].as_i64().map(year_from_unix),
        developer,
        summary: g["summary"].as_str().map(str::to_string),
    }
}

fn parse_steam_appdetails(v: &Value, appid: &str) -> Option<Metadata> {
    let d = &v[appid];
    if d["success"].as_bool() != Some(true) {
        return None;
    }
    let d = &d["data"];
    let genres: Vec<&str> = d["genres"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| x["description"].as_str()).collect())
        .unwrap_or_default();
    let release_year = d["release_date"]["date"].as_str().and_then(|s| {
        s.split(|c: char| !c.is_ascii_digit())
            .filter(|p| p.len() == 4)
            .find_map(|p| p.parse().ok())
    });
    Some(Metadata {
        genre: (!genres.is_empty()).then(|| genres.join(", ")),
        release_year,
        developer: d["developers"]
            .as_array()
            .and_then(|a| a.first())
            .and_then(|x| x.as_str())
            .map(str::to_string),
        summary: d["short_description"]
            .as_str()
            .map(str::to_string)
            .filter(|s| !s.is_empty()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn picks_sgdb_game() {
        let v = json!({"success": true, "data": [
            {"id": 1, "name": "Elden Ring Nightreign"},
            {"id": 2, "name": "ELDEN RING"}
        ]});
        assert_eq!(pick_sgdb_game(&v, "Elden Ring"), Some(2));
        assert_eq!(pick_sgdb_game(&v, "Completely Different"), None);
    }

    #[test]
    fn parses_sgdb_images() {
        let v = json!({"success": true, "data": [{"url": "https://a/full.png", "thumb": "https://a/t.png"}, {"nope": 1}]});
        let r = parse_sgdb_images(&v);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].thumb, "https://a/t.png");
    }

    #[test]
    fn igdb_parsing() {
        let v = json!([{
            "name": "Diablo IV",
            "first_release_date": 1685998800,
            "genres": [{"name": "Role-playing (RPG)"}, {"name": "Hack and slash/Beat 'em up"}],
            "cover": {"image_id": "co69sm"},
            "artworks": [{"image_id": "ar1"}],
            "involved_companies": [{"developer": false, "company": {"name": "Activision"}}, {"developer": true, "company": {"name": "Blizzard Entertainment"}}],
            "summary": "Hell is back."
        }]);
        let g = pick_igdb_game(&v, "Diablo® IV").unwrap();
        let m = igdb_metadata(&g);
        assert_eq!(m.release_year, Some(2023));
        assert_eq!(m.developer.as_deref(), Some("Blizzard Entertainment"));
        assert_eq!(
            m.genre.as_deref(),
            Some("Role-playing (RPG), Hack and slash/Beat 'em up")
        );
        assert_eq!(
            igdb_images(&g, ArtKind::Cover)[0].url,
            "https://images.igdb.com/igdb/image/upload/t_cover_big_2x/co69sm.jpg"
        );
        assert_eq!(igdb_images(&g, ArtKind::Hero).len(), 1);
    }

    #[test]
    fn steam_store_assets() {
        let item = json!({
            "appid": 2807960,
            "assets": {
                "asset_url_format": "steam/apps/2807960/5a1d4c7e0f2b/${FILENAME}?t=1730000000",
                "library_capsule": "library_600x900.jpg",
                "library_capsule_2x": "library_600x900_2x.jpg",
                "library_hero": "library_hero.jpg"
            }
        });
        assert_eq!(
            store_asset_urls(&item, ArtKind::Cover),
            vec![
                "https://shared.steamstatic.com/store_item_assets/steam/apps/2807960/5a1d4c7e0f2b/library_600x900_2x.jpg?t=1730000000",
                "https://shared.steamstatic.com/store_item_assets/steam/apps/2807960/5a1d4c7e0f2b/library_600x900.jpg?t=1730000000",
            ]
        );
        assert_eq!(store_asset_urls(&item, ArtKind::Hero).len(), 1);
        assert!(store_asset_urls(&json!({"appid": 1}), ArtKind::Cover).is_empty());
    }

    #[test]
    fn epic_catalog_images() {
        use base64::Engine;
        let json = serde_json::json!([
            {
                "id": "4fe75bbc5a674f4f9b356b5c90567da5",
                "namespace": "fn",
                "keyImages": [
                    { "type": "DieselGameBox", "url": "https://cdn1.epicgames.com/wide.jpg" },
                    { "type": "DieselGameBoxTall", "url": "https://cdn1.epicgames.com/tall.jpg" }
                ]
            },
            { "id": "dlc", "namespace": "fn", "keyImages": [] }
        ]);
        let bin = base64::engine::general_purpose::STANDARD.encode(json.to_string());
        let c = parse_epic_catalog(bin.as_bytes()).unwrap();
        let id = "fn:4fe75bbc5a674f4f9b356b5c90567da5:Fortnite";
        assert_eq!(
            epic_images(&c, id, ArtKind::Cover),
            vec!["https://cdn1.epicgames.com/tall.jpg"]
        );
        assert_eq!(
            epic_images(&c, id, ArtKind::Hero),
            vec!["https://cdn1.epicgames.com/wide.jpg"]
        );
        // Unknown item id: falls back to the namespace.
        assert_eq!(epic_images(&c, "fn:other:X", ArtKind::Cover).len(), 1);
        assert!(epic_images(&c, "zz:none:Y", ArtKind::Cover).is_empty());

        // The rewritten launcher's cache, with the classic one filling gaps.
        let v2 = serde_json::json!({"schemaVersion": 1, "items": {"abc": {"cachedAt": 1, "item": {
            "id": "abc",
            "namespace": "ns",
            "keyImages": [{ "type": "DieselGameBoxTall", "url": "https://cdn1.epicgames.com/new" }]
        }}}});
        let v2 = parse_epic_catalog(v2.to_string().as_bytes()).unwrap().or(c);
        assert_eq!(
            epic_images(&v2, "ns:abc:Abc", ArtKind::Cover),
            vec!["https://cdn1.epicgames.com/new"]
        );
        assert_eq!(epic_images(&v2, id, ArtKind::Cover).len(), 1);
    }

    #[test]
    fn large_images_are_scaled_down() {
        let big = image::RgbImage::from_pixel(1200, 1600, image::Rgb([200, 40, 90]));
        let mut png = std::io::Cursor::new(Vec::new());
        big.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let out = fit_image(png.get_ref(), Path::new("c.jpg"), ArtKind::Cover).unwrap();
        let img = image::load_from_memory(&out).unwrap();
        assert_eq!((img.width(), img.height()), (600, 800));
        // Small enough already: kept as it is.
        let small = image::RgbImage::from_pixel(600, 900, image::Rgb([0, 0, 0]));
        let mut png = std::io::Cursor::new(Vec::new());
        small.write_to(&mut png, image::ImageFormat::Png).unwrap();
        assert!(fit_image(png.get_ref(), Path::new("c.png"), ArtKind::Cover).is_none());
        assert!(fit_image(b"not an image", Path::new("c.jpg"), ArtKind::Cover).is_none());
    }

    #[test]
    fn recognises_the_same_picture() {
        use image::{DynamicImage, ImageFormat, Rgb, RgbImage, imageops};
        // Cover-like: gradients, a hard edge and fine detail.
        let cover = RgbImage::from_fn(1200, 1800, |x, y| {
            let line = if y > 1400 && (x / 12 + y / 40) % 3 == 0 {
                90
            } else {
                0
            };
            let edge = if x > 700 { 160 } else { 0 };
            Rgb([(x / 5) as u8, (y / 8) as u8, edge + line])
        });
        let jpeg = |img: &RgbImage, quality| {
            let mut out = Vec::new();
            let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality);
            img.write_with_encoder(enc).unwrap();
            out
        };
        let mut png = std::io::Cursor::new(Vec::new());
        cover.write_to(&mut png, ImageFormat::Png).unwrap();
        let png = png.into_inner();
        let small = DynamicImage::from(cover.clone())
            .resize(600, 900, imageops::FilterType::Lanczos3)
            .to_rgb8();
        assert!(same_picture(&png, &jpeg(&cover, 80)));
        assert!(same_picture(&png, &jpeg(&small, 70)));

        // A small badge in the corner makes it a new cover.
        let mut badge = small.clone();
        let label = RgbImage::from_pixel(120, 40, Rgb([255, 255, 255]));
        imageops::replace(&mut badge, &label, 20, 20);
        assert!(!same_picture(&png, &jpeg(&badge, 90)));
        // So does another shape.
        let square = imageops::crop_imm(&small, 0, 0, 600, 600).to_image();
        assert!(!same_picture(&png, &jpeg(&square, 90)));
        // Files that can't be decoded must match exactly.
        assert!(!same_picture(b"a", b"b") && same_picture(b"a", b"a"));
    }

    #[test]
    fn unchanged_images_are_not_downloaded_again() {
        use std::io::{BufRead, BufReader, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/c.jpg", server.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in server.incoming() {
                let mut stream = stream.unwrap();
                // Read the whole request before answering.
                let request: Vec<String> = BufReader::new(&stream)
                    .lines()
                    .map(|l| l.unwrap().to_lowercase())
                    .take_while(|l| !l.is_empty())
                    .collect();
                let known = request.iter().any(|l| l == "if-none-match: \"v1\"");
                let reply = if known {
                    "HTTP/1.1 304 Not Modified\r\nConnection: close\r\n\r\n"
                } else {
                    "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nETag: \"v1\"\r\n\
                     Content-Length: 3\r\nConnection: close\r\n\r\nabc"
                };
                stream.write_all(reply.as_bytes()).unwrap();
            }
        });
        let art = ArtClient::new(ArtworkKeys::default());
        let Fetched::Image { bytes, etag } = art.fetch(&url, None).unwrap() else {
            panic!("no image");
        };
        assert_eq!(bytes, b"abc");
        assert_eq!(etag.as_deref(), Some("\"v1\""));
        assert!(matches!(
            art.fetch(&url, etag.as_deref()).unwrap(),
            Fetched::Unchanged
        ));
        assert!(matches!(
            art.fetch(&url, Some("\"v0\"")).unwrap(),
            Fetched::Image { .. }
        ));
    }

    /// Answers one request with `head` and then `body`.
    fn serve(head: &str, body: Vec<u8>) -> String {
        use std::io::{BufRead, BufReader, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", server.local_addr().unwrap());
        let head = format!("HTTP/1.1 {head}\r\nConnection: close\r\n\r\n");
        std::thread::spawn(move || {
            let (mut stream, _) = server.accept().unwrap();
            let lines = BufReader::new(&stream).lines();
            lines
                .take_while(|l| l.as_ref().is_ok_and(|l| !l.is_empty()))
                .count();
            // The client may hang up before it has everything.
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        });
        url
    }

    #[test]
    fn stops_at_images_that_are_too_large() {
        let art = ArtClient::new(ArtworkKeys::default());
        let refused = |url: String| {
            let e = art.fetch(&url, None).err().unwrap();
            assert_eq!(e.to_string(), "Das Bild ist größer als 25 MB");
        };
        let max = MAX_IMAGE_BYTES as usize;
        let header = format!("200 OK\r\nContent-Length: {}", max + 1);
        refused(serve(&header, vec![]));
        refused(serve("200 OK", vec![0; max + 1]));
        assert!(art.fetch(&serve("200 OK", vec![0; max]), None).is_ok());
    }

    #[test]
    fn tells_a_wrong_key_from_a_service_that_is_down() {
        let art = ArtClient::new(ArtworkKeys::default());
        let check = |url: String| {
            let answer = art.http.get(url).send().and_then(|r| r.error_for_status());
            key_check(&answer.map_err(Error::from))
        };
        assert_eq!(check(serve("200 OK", vec![])), KeyCheck::Valid);
        for status in ["400 Bad Request", "401 Unauthorized", "403 Forbidden"] {
            assert_eq!(check(serve(status, vec![])), KeyCheck::Invalid);
        }
        assert_eq!(check(serve("503 Down", vec![])), KeyCheck::Unreachable);
        assert_eq!(check("http://127.0.0.1:1/".into()), KeyCheck::Unreachable);
        assert!(art.check_keys().steamgriddb.is_none() && art.check_keys().igdb.is_none());
    }

    #[test]
    fn keys_are_kept_replaced_or_removed() {
        let key = |s: &str| Some(s.to_string());
        let old = ArtworkKeys {
            steamgriddb: key("a"),
            igdb_client_id: key("b"),
            igdb_client_secret: key("c"),
        };
        let new = ArtworkKeys {
            steamgriddb: None,
            igdb_client_id: key(" new "),
            igdb_client_secret: key(""),
        };
        let keys = old.with(new);
        assert_eq!(keys.steamgriddb, key("a"));
        assert_eq!(keys.igdb_client_id, key("new"));
        assert_eq!(keys.igdb_client_secret, None);
    }

    #[test]
    fn only_images_of_the_services() {
        for url in [
            "https://shared.steamstatic.com/a.jpg",
            "https://cdn1.epicgames.com/a",
            "https://images.igdb.com/a.jpg",
            "https://cdn2.steamgriddb.com/a.png",
        ] {
            assert!(is_service_image(url), "{url}");
        }
        for url in [
            "http://images.igdb.com/a.jpg",
            "https://images.igdb.com.example.org/a.jpg",
            "https://evilsteamstatic.com/a.jpg",
            "https://127.0.0.1/a.jpg",
            "file:///C:/a.jpg",
            "",
        ] {
            assert!(!is_service_image(url), "{url}");
        }
        // The interface may show exactly these.
        let conf = include_str!("../../../src-tauri/tauri.conf.json");
        let conf: Value = serde_json::from_str(conf).unwrap();
        let csp = conf["app"]["security"]["csp"].as_str().unwrap();
        let rule = csp.split(';').find(|r| r.trim().starts_with("img-src"));
        let shown: Vec<_> = rule
            .unwrap()
            .split_whitespace()
            .filter_map(|s| s.strip_prefix("https:"))
            .map(|s| s.trim_start_matches('/'))
            .collect();
        assert_eq!(shown, IMAGE_HOSTS);
    }

    #[test]
    fn steam_search_needs_exact_name() {
        let v = serde_json::json!({ "items": [
            { "type": "app", "name": "A Way Out Soundtrack", "id": 1 },
            { "type": "app", "name": "A Way Out™", "id": 1222700 }
        ]});
        assert_eq!(
            pick_steam_search(&v, "A Way Out").as_deref(),
            Some("1222700")
        );
        assert_eq!(pick_steam_search(&v, "Honkai: Star Rail"), None);
    }

    #[test]
    fn steam_parsing() {
        let v = json!({"1086940": {"success": true, "data": {
            "genres": [{"description": "Abenteuer"}, {"description": "Rollenspiel"}],
            "release_date": {"date": "3. Aug. 2023"},
            "developers": ["Larian Studios"],
            "short_description": "Sammle deine Gruppe."
        }}});
        let m = parse_steam_appdetails(&v, "1086940").unwrap();
        assert_eq!(m.genre.as_deref(), Some("Abenteuer, Rollenspiel"));
        assert_eq!(m.release_year, Some(2023));
        assert_eq!(m.developer.as_deref(), Some("Larian Studios"));
        assert!(parse_steam_appdetails(&json!({"1": {"success": false}}), "1").is_none());
    }

    #[test]
    fn years() {
        assert_eq!(year_from_unix(0), 1970);
        assert_eq!(year_from_unix(1_704_067_199), 2023);
        assert_eq!(year_from_unix(1_704_067_200), 2024);
    }
}
