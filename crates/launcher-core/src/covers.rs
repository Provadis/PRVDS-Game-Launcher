//! Stored covers and hero images: keeps the replaced ones and notices when a
//! store has new art.
//!
//! Every image is a file in the covers folder with a row in the library. The
//! images a game had before stay available (up to
//! [`KEEP_PREVIOUS`](crate::library::KEEP_PREVIOUS) of each kind).

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::artwork::{
    ArtClient, ArtKind, ArtOption, Fetched, fit_image, image_extension, is_service_image,
    same_picture,
};
use crate::error::{Error, IoContext, Result};
use crate::library::Library;
use crate::model::{ArtOrigin, ArtVersion, Game, GamePatch};
use crate::msg;

/// Source of images the user brought along. Everything else is the name of
/// the service the image came from.
pub const OWN_IMAGE: &str = "own";

pub struct CoverStore<'a> {
    pub lib: &'a Mutex<Library>,
    pub dir: PathBuf,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtHistory {
    pub current: Option<ArtVersion>,
    /// Last replaced first.
    pub previous: Vec<ArtVersion>,
}

fn log_failure(game: &Game, e: &Error) {
    log::warn!("Cover von {} nicht geladen: {e}", game.name);
}

/// An image to store for a game.
struct NewImage {
    bytes: Vec<u8>,
    origin: ArtOrigin,
    /// Picked by the user, so the background check leaves it alone.
    chosen: bool,
}

impl CoverStore<'_> {
    /// Uses an image the user picked from the search results.
    pub fn choose_url(
        &self,
        art: &ArtClient,
        id: i64,
        kind: ArtKind,
        url: &str,
        source: &str,
    ) -> Result<Game> {
        let refused = || Error::Reason(msg!("Das ist kein Bild: {url}", url = url));
        if !is_service_image(url) {
            return Err(refused());
        }
        let Fetched::Image { bytes, etag } = art.fetch(url, None)? else {
            return Err(refused());
        };
        let image = NewImage {
            bytes,
            origin: ArtOrigin {
                source: Some(source.into()),
                url: Some(url.into()),
                etag,
            },
            chosen: true,
        };
        self.store(id, kind, image, None)
    }

    /// Uses an image of the user's own.
    pub fn choose_own(&self, id: i64, kind: ArtKind, bytes: Vec<u8>) -> Result<Game> {
        let image = NewImage {
            bytes,
            origin: ArtOrigin {
                source: Some(OWN_IMAGE.into()),
                ..Default::default()
            },
            chosen: true,
        };
        self.store(id, kind, image, None)
    }

    /// The image a game has and the ones it had before.
    pub fn history(&self, id: i64, kind: ArtKind) -> Result<ArtHistory> {
        let versions = self.lib.lock().unwrap().art_versions(id, kind)?;
        let (current, previous): (Vec<_>, Vec<_>) =
            versions.into_iter().partition(|v| v.replaced_at.is_none());
        Ok(ArtHistory {
            current: current.into_iter().next(),
            previous: previous
                .into_iter()
                .filter(|v| Path::new(&v.path).is_file())
                .collect(),
        })
    }

    /// Goes back to an earlier image, which then counts as picked by the user.
    pub fn restore(&self, id: i64, art_id: i64) -> Result<Game> {
        let lib = self.lib.lock().unwrap();
        let version = lib.art_version(id, art_id)?;
        if !PathBuf::from(&version.path).is_file() {
            return Err(Error::Reason(msg!("Dieses Bild gibt es nicht mehr")));
        }
        lib.use_art(id, art_id, true, None)
    }

    /// Loads the best art found now, even over an image the user picked.
    /// Nothing found: everything stays as it is.
    pub fn reload(&self, art: &ArtClient, game: &Game, kind: ArtKind) -> Result<Game> {
        match art.best(game, kind) {
            Some(o) => self.fetch_and_store(art, game, kind, &o, None),
            None => self.lib.lock().unwrap().game(game.id),
        }
    }

    /// Like [`Self::reload`] for cover and hero image. One that can't be loaded
    /// stays as it is and does not stop the other.
    pub fn reload_all(&self, art: &ArtClient, id: i64) -> Result<Game> {
        let mut game = self.lib.lock().unwrap().game(id)?;
        for kind in [ArtKind::Cover, ArtKind::Hero] {
            match self.reload(art, &game, kind) {
                Ok(updated) => game = updated,
                Err(e) => log_failure(&game, &e),
            }
        }
        Ok(game)
    }

    /// Loads the images a game lacks, and its metadata.
    pub fn complete(&self, art: &ArtClient, id: i64) -> Result<Game> {
        let game = self.lib.lock().unwrap().game(id)?;
        for (kind, path) in [
            (ArtKind::Cover, &game.cover_path),
            (ArtKind::Hero, &game.hero_path),
        ] {
            if path.is_none()
                && let Err(e) = self.check(art, &game, kind)
            {
                log_failure(&game, &e);
            }
        }
        let found = art.metadata(&game).unwrap_or_default();
        let patch = GamePatch {
            genre: found.genre.map(Some),
            release_year: found.release_year.map(Some),
            developer: found.developer.map(Some),
            summary: found.summary.map(Some),
            ..Default::default()
        };
        self.lib.lock().unwrap().update_game(id, &patch)
    }

    /// Runs [`Self::check`] for the given images. Returns the game if one of
    /// them changed.
    pub fn check_game(&self, art: &ArtClient, id: i64, kinds: &[ArtKind]) -> Option<Game> {
        let mut changed = None;
        for &kind in kinds {
            let game = self.lib.lock().unwrap().game(id).ok()?;
            match self.check(art, &game, kind) {
                Ok(new) => {
                    if (&new.cover_path, &new.hero_path) != (&game.cover_path, &game.hero_path) {
                        changed = Some(new);
                    }
                }
                Err(e) => log_failure(&game, &e),
            }
        }
        changed
    }

    /// Background check: loads a missing image, or replaces the current one
    /// if its store has a new one. Images the user picked are left alone.
    pub fn check(&self, art: &ArtClient, game: &Game, kind: ArtKind) -> Result<Game> {
        let current = self.lib.lock().unwrap().current_art(game.id, kind)?;
        let option = match &current {
            None => art.best(game, kind),
            Some(c) if c.chosen => None,
            Some(c) => art
                .best_from_store(game, kind)
                .filter(|o| may_replace(kind, c.source.as_deref(), &o.source)),
        };
        match option {
            Some(o) => self.fetch_and_store(art, game, kind, &o, Some(current)),
            None => self.lib.lock().unwrap().game(game.id),
        }
    }

    /// `checked`: the image a background check started from, see [`Self::store`].
    fn fetch_and_store(
        &self,
        art: &ArtClient,
        game: &Game,
        kind: ArtKind,
        option: &ArtOption,
        checked: Option<Option<ArtVersion>>,
    ) -> Result<Game> {
        // Only ask "changed since?" for the very image we still have.
        let etag = checked
            .as_ref()
            .and_then(|c| c.as_ref())
            .filter(|c| c.url.as_deref() == Some(&option.url))
            .filter(|c| PathBuf::from(&c.path).is_file())
            .and_then(|c| c.etag.as_deref());
        match art.fetch(&option.url, etag)? {
            Fetched::Unchanged => self.lib.lock().unwrap().game(game.id),
            Fetched::Image { bytes, etag } => {
                let image = NewImage {
                    bytes,
                    origin: ArtOrigin {
                        source: Some(option.source.clone()),
                        url: Some(option.url.clone()),
                        etag,
                    },
                    chosen: false,
                };
                self.store(game.id, kind, image, checked.map(|c| c.map(|c| c.id)))
            }
        }
    }

    /// Makes `image` the current one. An image the game already has or had is
    /// used again instead of being stored twice.
    ///
    /// `expected` is the id of the image a background check started from: if
    /// the user picked another one meanwhile, theirs stays.
    fn store(
        &self,
        id: i64,
        kind: ArtKind,
        image: NewImage,
        expected: Option<Option<i64>>,
    ) -> Result<Game> {
        let path = self.new_path(id, kind, image_extension(&image.bytes)?);
        let bytes = fit_image(&image.bytes, &path, kind).unwrap_or(image.bytes);
        let versions = self.lib.lock().unwrap().art_versions(id, kind)?;
        let known = versions.into_iter().find(|v| {
            std::fs::read(&v.path).is_ok_and(|old| {
                // A picked image may differ in details only the user cares about.
                old == bytes || (!image.chosen && same_picture(&old, &bytes))
            })
        });
        if known.is_none() {
            std::fs::create_dir_all(&self.dir).ctx(&self.dir)?;
            std::fs::write(&path, &bytes).ctx(&path)?;
        }

        let lib = self.lib.lock().unwrap();
        let result = (|| {
            if let Some(expected) = expected
                && lib.current_art(id, kind)?.map(|c| (c.id, c.chosen))
                    != expected.map(|e| (e, false))
            {
                return Ok((lib.game(id)?, vec![path.to_string_lossy().into_owned()]));
            }
            match &known {
                Some(v) => Ok((
                    lib.use_art(id, v.id, image.chosen, Some(&image.origin))?,
                    vec![],
                )),
                None => lib.add_art(
                    id,
                    kind,
                    &path.to_string_lossy(),
                    &image.origin,
                    image.chosen,
                ),
            }
        })();
        match result {
            Ok((game, unused)) => {
                self.remove_files(&unused);
                Ok(game)
            }
            Err(e) => {
                if known.is_none() {
                    let _ = std::fs::remove_file(&path);
                }
                Err(e)
            }
        }
    }

    /// Deletes image files, but only ever inside our own covers folder.
    pub fn remove_files(&self, paths: &[String]) {
        for p in paths.iter().map(PathBuf::from) {
            if p.starts_with(&self.dir) {
                let _ = std::fs::remove_file(p);
            }
        }
    }

    fn new_path(&self, id: i64, kind: ArtKind, ext: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        self.dir
            .join(format!("{id}-{}-{nanos}.{ext}", kind.as_str()))
    }
}

/// Whether the background check may swap art from `current` for art from
/// `candidate`. Never for a worse source: that is what a search finds when
/// the better one is unreachable for a moment.
fn may_replace(kind: ArtKind, current: Option<&str>, candidate: &str) -> bool {
    let rank = |source: Option<&str>| match (source, kind) {
        (Some("Epic"), _) => 0,
        (Some("Steam"), _) => 1,
        // See `ArtClient::best` for why heroes rank the other way round.
        (Some("IGDB"), ArtKind::Cover) => 2,
        (Some("IGDB"), ArtKind::Hero) => 4,
        // SteamGridDB, or stored before the source was remembered.
        _ => 3,
    };
    rank(Some(candidate)) <= rank(current)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::KEEP_PREVIOUS;
    use crate::model::NewGame;

    fn picture(shade: u8) -> Vec<u8> {
        let img = image::RgbImage::from_fn(60, 90, |x, _| {
            image::Rgb([shade, if x < 30 { 0 } else { 255 }, 90])
        });
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    fn found(bytes: Vec<u8>) -> NewImage {
        NewImage {
            bytes,
            origin: ArtOrigin {
                source: Some("Steam".into()),
                url: Some("https://x/c.png".into()),
                etag: None,
            },
            chosen: false,
        }
    }

    fn library() -> (tempfile::TempDir, Mutex<Library>, i64) {
        let lib = Library::open_in_memory().unwrap();
        let id = lib
            .add_game(&NewGame {
                name: "Hades II".into(),
                ..Default::default()
            })
            .unwrap()
            .id;
        (tempfile::tempdir().unwrap(), Mutex::new(lib), id)
    }

    fn files(dir: &Path) -> usize {
        std::fs::read_dir(dir).unwrap().count()
    }

    const COVER: ArtKind = ArtKind::Cover;

    #[test]
    fn a_new_cover_archives_the_old_one() {
        let (dir, lib, id) = library();
        let store = CoverStore {
            lib: &lib,
            dir: dir.path().into(),
        };
        let first = store.store(id, COVER, found(picture(0)), None).unwrap();
        // The same picture again: nothing new.
        let same = store.store(id, COVER, found(picture(2)), None).unwrap();
        assert_eq!(same.cover_path, first.cover_path);
        assert_eq!(files(dir.path()), 1);

        let second = store.store(id, COVER, found(picture(200)), None).unwrap();
        assert_ne!(second.cover_path, first.cover_path);
        let versions = lib.lock().unwrap().art_versions(id, COVER).unwrap();
        assert_eq!(versions.len(), 2);
        assert_eq!(Some(&versions[1].path), first.cover_path.as_ref());
        assert!(versions[0].replaced_at.is_none() && versions[1].replaced_at.is_some());
        assert_eq!(versions[1].source.as_deref(), Some("Steam"));

        // Back to the old one: it now counts as picked, no file was copied.
        let back = store.restore(id, versions[1].id).unwrap();
        assert_eq!(back.cover_path, first.cover_path);
        let current = lib.lock().unwrap().current_art(id, COVER).unwrap().unwrap();
        assert!(current.chosen);
        assert_eq!(files(dir.path()), 2);

        // An earlier file that is gone can't be restored.
        assert_eq!(store.history(id, COVER).unwrap().previous.len(), 1);
        std::fs::remove_file(&versions[0].path).unwrap();
        assert_eq!(store.history(id, COVER).unwrap().previous.len(), 0);
        assert!(store.restore(id, versions[0].id).is_err());
        // Nor can one of another game.
        assert!(store.restore(id + 1, versions[1].id).is_err());
    }

    #[test]
    fn a_check_never_overrides_the_users_choice() {
        let (dir, lib, id) = library();
        let store = CoverStore {
            lib: &lib,
            dir: dir.path().into(),
        };
        store.store(id, COVER, found(picture(0)), None).unwrap();
        let checked = lib.lock().unwrap().current_art(id, COVER).unwrap();
        let expected = Some(checked.map(|c| c.id));

        // Picked while the check was still downloading.
        let own = store.choose_own(id, COVER, picture(120)).unwrap();
        let after = store
            .store(id, COVER, found(picture(200)), expected)
            .unwrap();
        assert_eq!(after.cover_path, own.cover_path);
        assert_eq!(files(dir.path()), 2);

        // Later checks don't even look for a new one.
        let art = ArtClient::new(Default::default());
        let after = store.check(&art, &own, COVER).unwrap();
        assert_eq!(after.cover_path, own.cover_path);

        // The current image pinned while the check was downloading.
        let current = lib.lock().unwrap().current_art(id, COVER).unwrap();
        let expected = Some(current.map(|c| c.id));
        let after = store
            .store(id, COVER, found(picture(200)), expected)
            .unwrap();
        assert_eq!(after.cover_path, own.cover_path);
    }

    #[test]
    fn a_picked_image_is_taken_even_if_similar() {
        let (dir, lib, id) = library();
        let store = CoverStore {
            lib: &lib,
            dir: dir.path().into(),
        };
        let a = store.store(id, COVER, found(picture(0)), None).unwrap();
        let b = store.choose_own(id, COVER, picture(2)).unwrap();
        assert_ne!(a.cover_path, b.cover_path);
        // Picking the first one's exact bytes reuses its file.
        let c = store.choose_own(id, COVER, picture(0)).unwrap();
        assert_eq!(a.cover_path, c.cover_path);
        assert_eq!(files(dir.path()), 2);
    }

    #[test]
    fn only_the_latest_covers_are_kept() {
        let (dir, lib, id) = library();
        let store = CoverStore {
            lib: &lib,
            dir: dir.path().into(),
        };
        for i in 0..KEEP_PREVIOUS as u8 + 3 {
            store.choose_own(id, COVER, picture(i * 15)).unwrap();
        }
        assert_eq!(files(dir.path()), KEEP_PREVIOUS + 1);
        let lib = lib.lock().unwrap();
        let versions = lib.art_versions(id, COVER).unwrap();
        assert_eq!(versions.len(), KEEP_PREVIOUS + 1);
        assert!(versions.iter().all(|v| Path::new(&v.path).is_file()));
        assert_eq!(lib.delete_game(id).unwrap().len(), KEEP_PREVIOUS + 1);
    }

    #[test]
    fn worse_sources_never_replace_better_ones() {
        use ArtKind::{Cover, Hero};
        assert!(may_replace(Cover, Some("Steam"), "Steam"));
        assert!(may_replace(Cover, Some("SteamGridDB"), "IGDB"));
        assert!(may_replace(Cover, None, "Steam"));
        assert!(may_replace(Hero, None, "Epic"));
        assert!(!may_replace(Cover, Some("Epic"), "Steam"));
        assert!(!may_replace(Cover, Some("Steam"), "IGDB"));
        assert!(!may_replace(Hero, None, "IGDB"));
    }

    #[test]
    fn refused_images_change_nothing() {
        let (dir, lib, id) = library();
        let store = CoverStore {
            lib: &lib,
            dir: dir.path().into(),
        };
        let own = store.choose_own(id, COVER, picture(0)).unwrap();
        assert!(own.cover_path.as_ref().unwrap().ends_with(".png"));
        for bytes in [&b""[..], b"<html>", b"MZ\x90\0"] {
            assert!(store.choose_own(id, COVER, bytes.to_vec()).is_err());
        }
        let art = ArtClient::new(Default::default());
        let url = "https://example.org/c.png";
        assert!(store.choose_url(&art, id, COVER, url, "Steam").is_err());
        let game = lib.lock().unwrap().game(id).unwrap();
        assert_eq!(game.cover_path, own.cover_path);
        assert_eq!(files(dir.path()), 1);
    }
}
