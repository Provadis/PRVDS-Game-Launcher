use serde::{Deserialize, Serialize};

use crate::bookmarks::Bookmark;

/// Store/launcher a game belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Steam,
    Epic,
    Ubisoft,
    Ea,
    Battlenet,
    Riot,
    Other,
}

impl Platform {
    pub const ALL: [Platform; 7] = [
        Platform::Steam,
        Platform::Epic,
        Platform::Ubisoft,
        Platform::Ea,
        Platform::Battlenet,
        Platform::Riot,
        Platform::Other,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Platform::Steam => "steam",
            Platform::Epic => "epic",
            Platform::Ubisoft => "ubisoft",
            Platform::Ea => "ea",
            Platform::Battlenet => "battlenet",
            Platform::Riot => "riot",
            Platform::Other => "other",
        }
    }

    pub fn parse(s: &str) -> Platform {
        match s {
            "steam" => Platform::Steam,
            "epic" => Platform::Epic,
            "ubisoft" => Platform::Ubisoft,
            "ea" => Platform::Ea,
            "battlenet" => Platform::Battlenet,
            "riot" => Platform::Riot,
            _ => Platform::Other,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Platform::Steam => "Steam",
            Platform::Epic => "Epic",
            Platform::Ubisoft => "Ubisoft",
            Platform::Ea => "EA",
            Platform::Battlenet => "Battle.net",
            Platform::Riot => "Riot",
            Platform::Other => "Sonstige",
        }
    }
}

/// How far the user is with a game.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Planned,
    Playing,
    Finished,
    Dropped,
    /// Also what a value from a newer version becomes.
    #[default]
    #[serde(other)]
    None,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::None => "none",
            Status::Planned => "planned",
            Status::Playing => "playing",
            Status::Finished => "finished",
            Status::Dropped => "dropped",
        }
    }

    pub fn parse(s: &str) -> Status {
        match s {
            "planned" => Status::Planned,
            "playing" => Status::Playing,
            "finished" => Status::Finished,
            "dropped" => Status::Dropped,
            _ => Status::None,
        }
    }
}

/// How a game got into the library.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GameSource {
    /// Imported from a desktop shortcut.
    #[default]
    Desktop,
    /// Read from a launcher's install data.
    Connector,
}

impl GameSource {
    pub fn as_str(self) -> &'static str {
        match self {
            GameSource::Desktop => "desktop",
            GameSource::Connector => "connector",
        }
    }

    pub fn parse(s: &str) -> GameSource {
        if s == "connector" {
            GameSource::Connector
        } else {
            GameSource::Desktop
        }
    }
}

/// A game in the library.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub id: i64,
    pub name: String,
    pub platform: Platform,
    /// The service it was detected as, if the user picked another one.
    pub store_platform: Option<Platform>,
    /// Store specific id (Steam AppID, Epic app name, Ubisoft id, ...).
    pub platform_id: Option<String>,
    /// Shortcut file inside the library folder that is opened to start the
    /// game. Empty for connector games.
    pub shortcut_path: String,
    /// Where the shortcut lived before it was imported.
    pub original_path: Option<String>,
    /// Import journal entry, used for undo.
    pub journal_id: Option<String>,
    /// Target of a `.lnk` (exe path) or URL of a `.url`.
    pub launch_target: Option<String>,
    /// Arguments for an exe `launch_target` (connector games, e.g. Riot).
    pub launch_args: Option<String>,
    /// Where the game came from.
    pub source: GameSource,
    /// False once a launcher sync no longer finds the game.
    pub installed: bool,
    pub install_dir: Option<String>,
    /// Exe file name used to detect the running game for playtime tracking.
    pub process_exe: Option<String>,
    pub cover_path: Option<String>,
    pub hero_path: Option<String>,
    pub added_at: i64,
    pub last_played: Option<i64>,
    pub play_count: i64,
    pub playtime_secs: i64,
    pub favorite: bool,
    pub hidden: bool,
    pub genre: Option<String>,
    pub release_year: Option<i32>,
    pub developer: Option<String>,
    pub summary: Option<String>,
    pub tags: Vec<String>,
    pub collections: Vec<i64>,
    /// Links and programs that can open before the game starts.
    pub bookmarks: Vec<Bookmark>,
    /// Whether a normal start opens the bookmarks first.
    pub launch_with_bookmarks: bool,
    pub status: Status,
    /// Free text of the user.
    pub notes: String,
    /// Space on disk; `None` if unknown.
    pub size_bytes: Option<i64>,
}

impl Game {
    /// The service `platform_id` belongs to, whatever the user changed.
    pub fn store(&self) -> Platform {
        self.store_platform.unwrap_or(self.platform)
    }
}

/// Data needed to add a game.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewGame {
    pub name: String,
    pub platform: Option<Platform>,
    /// Set if `platform` is a correction of this one.
    pub store_platform: Option<Platform>,
    pub platform_id: Option<String>,
    /// Empty for connector games, which have no shortcut.
    pub shortcut_path: String,
    pub original_path: Option<String>,
    pub journal_id: Option<String>,
    pub launch_target: Option<String>,
    pub launch_args: Option<String>,
    pub source: GameSource,
    pub install_dir: Option<String>,
    pub process_exe: Option<String>,
}

/// For fields that can be emptied: `null` is `Some(None)`, unlike a field that
/// is not there at all.
fn given<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::deserialize(d).map(Some)
}

/// Fields the user (or the metadata fetcher) can change. `None` means "keep",
/// `Some(None)` empties the field.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GamePatch {
    pub name: Option<String>,
    /// Corrects the service. What it was detected as is remembered, so the
    /// launchers still recognise the game.
    pub platform: Option<Platform>,
    /// Another exe to start, for games without a shortcut.
    pub launch_exe: Option<String>,
    pub favorite: Option<bool>,
    pub hidden: Option<bool>,
    #[serde(default, deserialize_with = "given")]
    pub install_dir: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")]
    pub process_exe: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")]
    pub genre: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")]
    pub release_year: Option<Option<i32>>,
    #[serde(default, deserialize_with = "given")]
    pub developer: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")]
    pub summary: Option<Option<String>>,
    pub launch_with_bookmarks: Option<bool>,
    pub status: Option<Status>,
    pub notes: Option<String>,
}

/// Where a stored cover or hero image came from. Unknown (all `None`) for
/// images stored before this was remembered.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArtOrigin {
    pub source: Option<String>,
    pub url: Option<String>,
    pub etag: Option<String>,
}

/// A cover or hero image a game has or had.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtVersion {
    pub id: i64,
    pub path: String,
    pub source: Option<String>,
    #[serde(skip)]
    pub url: Option<String>,
    #[serde(skip)]
    pub etag: Option<String>,
    /// Picked by the user, so it is not replaced automatically.
    pub chosen: bool,
    /// When another image took its place. `None` for the current one.
    pub replaced_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    pub id: i64,
    pub name: String,
    pub game_count: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: i64,
    pub game_id: i64,
    pub started_at: i64,
    pub ended_at: i64,
    pub duration_secs: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_patch_tells_null_from_missing() {
        let patch = |json| serde_json::from_str::<GamePatch>(json).unwrap();
        assert_eq!(patch("{}").install_dir, None);
        let p = patch(r#"{"installDir":null,"processExe":"a.exe","releaseYear":null}"#);
        assert_eq!(p.install_dir, Some(None));
        assert_eq!(p.process_exe, Some(Some("a.exe".into())));
        assert_eq!(p.release_year, Some(None));
        assert_eq!(p.genre, None);
    }

    #[test]
    fn emptied_fields_stay_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        let lib = crate::library::Library::open(&db).unwrap();
        let new = NewGame {
            name: "Hades II".into(),
            install_dir: Some("C:/Hades".into()),
            process_exe: Some("hades.exe".into()),
            ..Default::default()
        };
        let id = lib.add_game(&new).unwrap().id;
        let json = r#"{"installDir":null,"processExe":null}"#;
        lib.update_game(id, &serde_json::from_str(json).unwrap())
            .unwrap();
        drop(lib);
        let g = crate::library::Library::open(&db)
            .unwrap()
            .game(id)
            .unwrap();
        assert_eq!((g.install_dir, g.process_exe), (None, None));
    }
}
