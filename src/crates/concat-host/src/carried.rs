// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

//! A project's copies of the effect packages it uses.
//!
//! A project keeps, in [`folder`], a copy of every package its clips use
//! that did not ship with the app: the library's, and the user's own. So a
//! project copied to another computer opens there with every effect it
//! was made with, offline, and a library that has since moved on, or
//! taken an effect back, does not take the look out of an edit made with
//! it. The copies are package folders like any other, read by the
//! catalogue as [`concat_effects::Sources::carried`]: the one in hand
//! comes first unless the copy is a later version of a package the app
//! keeps itself, and the user's own packages are never stood in for.
//!
//! [`carry`] runs after each save. It copies what the document has come
//! to use, leaves alone a copy of a package this computer does not have
//! (it is someone else's, and the only one), and lets go of a copy of a
//! package the document no longer uses.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use concat_effects::Catalogue;

/// The folder in the project `root` its copies are kept in.
pub fn folder(root: &Path) -> PathBuf {
    root.join("effects")
}

/// What [`carry`] did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Carried {
    /// The copies written, new or changed.
    pub written: Vec<String>,
    /// The copies let go of.
    pub dropped: Vec<String>,
}

/// The copies last written, by where they went: the folder they came from
/// and its files' sizes and times then. A save that finds them the same
/// reads no file.
static WRITTEN: Mutex<Option<HashMap<PathBuf, (PathBuf, String)>>> = Mutex::new(None);

/// Brings the copies in the project `root` level with `used`, the ids of
/// the packages its document uses, as `catalogue` - the one installed,
/// [`Catalogue::builtin`] - has them. Nothing here fails a save: what
/// cannot be written is logged and tried again at the next.
pub fn carry(root: &Path, used: &BTreeSet<&str>, catalogue: &Catalogue) -> Carried {
    let kept = folder(root);
    let mut carried = Carried::default();
    // A project may already contain an effects folder belonging to its owner.
    if kept.is_symlink() {
        return carried;
    }
    let mut keep: BTreeSet<String> = BTreeSet::new();
    for id in used {
        let Some(package) = catalogue.get(id) else {
            // Not here: a copy the project has is the only one, kept.
            keep.insert((*id).to_owned());
            continue;
        };
        let Some(source) = package.folder.as_deref() else {
            // The project may carry a newer version from another device.
            keep.insert(package.id().to_owned());
            continue;
        };
        let name = package.id().to_owned();
        let target = kept.join(&name);
        keep.insert(name.clone());
        if source == target {
            continue;
        }
        let stamp = stamp(source);
        let unchanged = WRITTEN
            .lock()
            .ok()
            .and_then(|written| written.as_ref()?.get(&target).cloned())
            .is_some_and(|(from, then)| from == source && then == stamp)
            && target.is_dir();
        if unchanged {
            continue;
        }
        match copy_package(source, &kept, package) {
            Ok(true) => carried.written.push(name),
            Ok(false) => {}
            Err(error) => {
                log::warn!(
                    "project: the effect {name} could not be kept in the project: {error}; tried again at the next save"
                );
                continue;
            }
        }
        if let Ok(mut written) = WRITTEN.lock() {
            written
                .get_or_insert_with(HashMap::new)
                .insert(target, (source.to_path_buf(), stamp));
        }
    }
    if let Ok(folders) = concat_effects::package_folders(&kept) {
        for gone in folders {
            let Some(name) = gone.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if keep.contains(name) || !managed(&gone) {
                continue;
            }
            match std::fs::remove_dir_all(&gone) {
                Ok(()) => carried.dropped.push(name.to_owned()),
                Err(error) => log::warn!(
                    "project: the copy of {name} it no longer uses could not be removed: {error}"
                ),
            }
        }
    }
    if !carried.dropped.is_empty() {
        let _ = fs::remove_dir(&kept);
    }
    if !carried.written.is_empty() || !carried.dropped.is_empty() {
        log::info!(
            "project: effects kept in the project: {} written, {} let go",
            carried.written.len(),
            carried.dropped.len()
        );
    }
    carried
}

// A portable project can contain older copies or the user's own folders.
// Only replace or prune an unchanged copy that we wrote ourselves.
const MARKER: &str = ".cutzi-copy";

fn contents(dir: &Path) -> io::Result<Vec<u8>> {
    use sha2::{Digest, Sha256};
    let mut files = BTreeSet::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            return Err(io::Error::other("unexpected entry in an effect copy"));
        }
        if entry.file_name() != MARKER {
            files.insert(entry.file_name());
        }
    }
    let mut digest = Sha256::new();
    for file in files {
        digest.update(file.as_encoded_bytes());
        digest.update([0]);
        let mut input = fs::File::open(dir.join(file))?;
        digest.update(input.metadata()?.len().to_le_bytes());
        io::copy(&mut input, &mut digest)?;
    }
    Ok(digest.finalize().to_vec())
}

fn managed(dir: &Path) -> bool {
    !dir.is_symlink()
        && fs::read(dir.join(MARKER)).is_ok_and(|hash| contents(dir).is_ok_and(|now| now == hash))
}

/// Copy only the files read by the package loader. Stage under a separate
/// parent so neither incomplete copies nor backups appear in the catalogue.
fn copy_package(source: &Path, kept: &Path, package: &concat_effects::Package) -> io::Result<bool> {
    let target = kept.join(package.id());
    let replace = target.try_exists()?;
    if target.is_symlink() || (replace && !managed(&target)) {
        return Err(io::Error::other("the destination contains user files"));
    }
    fs::create_dir_all(kept)?;
    let staging = tempfile::tempdir_in(kept)?;
    let next = staging.path().join("new");
    fs::create_dir(&next)?;
    let mut files = vec!["effect.toml"];
    if package.shader().is_some() || package.transition().is_some() {
        files.push("effect.wgsl");
    }
    if source.join("fixtures.toml").is_file() {
        files.push("fixtures.toml");
    }
    if let Some(table) = &package.manifest.lut {
        files.push(&table.file);
    }
    for file in files {
        let path = source.join(file);
        if !fs::symlink_metadata(&path)?.is_file() {
            return Err(io::Error::other("expected a regular package file"));
        }
        fs::copy(path, next.join(file))?;
    }
    let hash = contents(&next)?;
    if replace && fs::read(target.join(MARKER))? == hash {
        return Ok(false);
    }
    fs::write(next.join(MARKER), hash)?;
    let old = staging.path().join("old");
    if replace {
        fs::rename(&target, &old)?;
    }
    if let Err(error) = fs::rename(&next, &target) {
        if replace && fs::rename(&old, &target).is_err() {
            log::warn!(
                "project: retained previous effect in {}",
                staging.keep().display()
            );
        }
        return Err(error);
    }
    Ok(true)
}

/// The names, sizes and times of the files of the package in `folder`:
/// what tells a package unchanged without reading it.
fn stamp(folder: &Path) -> String {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return String::new();
    };
    let mut files: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let meta = entry.metadata().ok()?;
            let modified = meta
                .modified()
                .ok()?
                .duration_since(std::time::UNIX_EPOCH)
                .ok()?
                .as_nanos();
            meta.is_file().then(|| {
                format!(
                    "{}:{}:{modified}",
                    entry.file_name().to_string_lossy(),
                    meta.len()
                )
            })
        })
        .collect();
    files.sort();
    files.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package(dir: &Path, id: &str, version: u32) -> PathBuf {
        let folder = dir.join(id);
        std::fs::create_dir_all(&folder).expect("folder");
        std::fs::write(
            folder.join("effect.toml"),
            format!(
                "format = {}\n\n[effect]\nid = \"{id}\"\nname = \"{id}\"\nkind = \"filter\"\ncategory = \"Mono\"\nversion = {version}\n\n[wgsl]\nentry = \"effect.wgsl\"\n",
                concat_effects::FORMAT
            ),
        )
        .expect("manifest");
        std::fs::write(
            folder.join("effect.wgsl"),
            "fn effect(uv: vec2<f32>) -> vec4<f32> { return sample(uv); }",
        )
        .expect("shader");
        folder
    }

    #[test]
    fn another_device_keeps_the_projects_newer_copy_even_when_its_source_disappears() {
        let home = tempfile::tempdir().expect("home");
        let project = home.path().join("project");
        let kept = folder(&project);
        let source = package(&home.path().join("library"), "concat.mono", 8);
        let effect = concat_effects::Package::from_library(&source).expect("effect");
        assert!(copy_package(&source, &kept, &effect).expect("first copy"));
        let target = kept.join("concat.mono");
        let used = BTreeSet::from(["concat.mono"]);
        assert_eq!(
            carry(&project, &used, Catalogue::builtin()),
            Carried::default()
        );
        let next = package(&home.path().join("library"), "concat.mono", 9);
        let update = concat_effects::Package::from_library(&next).expect("update");
        fs::remove_file(next.join("effect.wgsl")).expect("remove source shader");
        assert!(copy_package(&next, &kept, &update).is_err());
        let saved = concat_effects::Package::from_library(&target).expect("previous copy");
        assert_eq!(saved.manifest.effect.version, 8);
        let next = package(&home.path().join("library"), "concat.mono", 9);
        assert!(copy_package(&next, &kept, &update).expect("retry update"));
        let saved = concat_effects::Package::from_library(&target).expect("updated copy");
        assert_eq!(saved.manifest.effect.version, 9);
    }

    #[test]
    fn unrelated_files_are_not_copied_replaced_or_pruned() {
        let home = tempfile::tempdir().expect("home");
        let project = home.path().join("project");
        let source = package(&home.path().join("own"), "tester.look", 2);
        let kept = folder(&project);
        fs::write(source.join("private.txt"), "not part of the effect").unwrap();
        let other = package(&kept, "other.effect", 1);
        let effect = concat_effects::Package::from_folder(&source).unwrap();
        assert!(copy_package(&source, &kept, &effect).unwrap());
        let target = kept.join("tester.look");
        assert!(!target.join("private.txt").exists());
        assert!(!copy_package(&source, &kept, &effect).unwrap());
        fs::write(target.join("notes.txt"), "keep").unwrap();
        assert!(copy_package(&source, &kept, &effect).is_err());
        let none = carry(&project, &BTreeSet::new(), &Catalogue::new());
        assert!(none.dropped.is_empty());
        assert!(other.join("effect.toml").exists());
        assert!(target.join("notes.txt").exists());
    }

    /// The library's packages a project uses are kept in it, a built-in's
    /// is not; a copy of one this computer lacks stays; one no longer used
    /// goes; and the copy kept opens the project on a computer with no
    /// library, as the catalogue's carried source.
    #[test]
    fn a_project_keeps_the_effects_it_uses() {
        let home = tempfile::tempdir().expect("a folder");
        let (own, library, project) = (
            home.path().join("own"),
            home.path().join("library"),
            home.path().join("project"),
        );
        std::fs::create_dir_all(&own).expect("folder");
        std::fs::create_dir_all(&project).expect("folder");
        package(&library, "concat.from-the-library", 3);
        package(&library, "concat.unused", 1);
        // A copy the project brought from elsewhere, of a package not here.
        for id in ["someone.elses", "concat.once-used"] {
            let copy = package(&folder(&project), id, 1);
            fs::write(copy.join(MARKER), contents(&copy).unwrap()).unwrap();
        }
        let pass = &mut |_: &concat_effects::Package| Ok(());
        let (here, refused) = Catalogue::assemble(
            &concat_effects::Sources {
                own: &own,
                library: &library,
                carried: None,
                recalled: &[],
            },
            pass,
        );
        assert!(refused.all().next().is_none());

        let used: BTreeSet<&str> = ["concat.from-the-library", "concat.mono", "someone.elses"]
            .into_iter()
            .collect();
        let first = carry(&project, &used, &here);
        assert_eq!(first.written, ["concat.from-the-library"]);
        assert_eq!(first.dropped, ["concat.once-used"]);
        let kept = folder(&project);
        assert!(kept.join("concat.from-the-library/effect.wgsl").is_file());
        assert!(kept.join("someone.elses/effect.toml").is_file());
        assert!(
            !kept.join("concat.mono").exists(),
            "a built-in ships with every app"
        );
        assert!(!kept.join("concat.unused").exists());

        // Again, with nothing changed: nothing written.
        assert_eq!(carry(&project, &used, &here), Carried::default());

        // On a computer with no library, the project brings its effects.
        let bare = tempfile::tempdir().expect("a folder");
        let (there, _) = Catalogue::assemble(
            &concat_effects::Sources {
                own: bare.path(),
                library: &bare.path().join("library"),
                carried: Some(&kept),
                recalled: &[],
            },
            pass,
        );
        let brought = there.get("concat.from-the-library").expect("brought");
        assert!(brought.carried);
        assert_eq!(brought.manifest.effect.version, 3);
        assert!(there.get("someone.elses").is_some());

        // Saved there, its copies are what it reads, and stay as they are.
        assert_eq!(carry(&project, &used, &there), Carried::default());
        // Nothing used: every copy goes, and the folder with them.
        let none = carry(&project, &BTreeSet::new(), &there);
        assert_eq!(none.dropped, ["concat.from-the-library", "someone.elses"]);
        assert!(!kept.exists());
    }
}
