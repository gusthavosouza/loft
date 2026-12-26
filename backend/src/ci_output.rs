//! The `outputs` of a CI recipe's command (docs/loft-ci.md): the files it delivers, such as a built app, which Loft CI
//! copies out of its checkout once the command passed, into a folder of that CI run (the **CI output**), because the
//! project's next CI run writes over the checkout. This module reads their paths and copies them; when, and until when
//! they stay, is [`crate::loft_ci`]'s.
//!
//! - A path is written as a check's `paths` are ([`crate::ci_paths`]), from the repo's root, but it names what it
//!   matches: a file, or a folder with everything in it. `dist/**` is the folder `dist`.
//! - Each file is copied with [`std::fs::copy`], which shares the data instead of writing it again where the file system
//!   can: a clone on APFS, `copy_file_range` on Linux (Btrfs, XFS). Anywhere else it is a plain copy.
//! - Nothing from outside the checkout is copied: not through a symlink either.

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::sys::Canonical;

/// The most files and folders of one path a CI run's record names: the rest are kept all the same.
const NAMED: usize = 20;

/// The most symlinks followed to tell where one leads, as the systems' own limits are.
const MAX_HOPS: usize = 40;

/// What a CI run kept for one path of a command's `outputs`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Output {
    /// As the recipe writes it.
    pub path: String,
    /// The files and folders it kept, from the checkout's root, the first [`NAMED`]. Empty before the command passed, and
    /// when it left none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// How many more it kept.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub more: usize,
    /// The symlinks in its folders that lead out of them, left out.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub links: usize,
    /// Why Loft couldn't keep it, or the rest of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

impl Output {
    /// The output `path` of a command that hasn't passed.
    pub fn of(path: &str) -> Output {
        Output { path: path.into(), ..Default::default() }
    }
}

/// What's wrong with the path `path` of a command's `outputs`, as the end of "`build` has the output `…`, …": None when
/// Loft can read it.
pub fn problem(path: &str) -> Option<String> {
    crate::ci_paths::problem(path).or_else(|| path.split('/').all(|n| matches!(n, "*" | "**")).then(|| "which is the whole checkout: list only the files the command delivers".into()))
}

/// Copies what `path` (one with no [`problem`]) names in `checkout` into the folder `to`, each at its own path from the
/// checkout's root. Blocking.
pub fn keep(checkout: &Path, to: &Path, path: &str) -> Output {
    let mut out = Output::of(path);
    let real = match checkout.canonical() {
        Ok(r) => r,
        Err(e) => return Output { error: Some(e.to_string()), ..out },
    };
    for file in named(checkout, path) {
        if let Err(e) = copy(&real, &checkout.join(&file), &to.join(&file), &mut out.links) {
            out.error = Some(format!("`{file}`: {e}"));
            break;
        }
        if out.files.len() < NAMED {
            out.files.push(file);
        } else {
            out.more += 1;
        }
    }
    out
}

/// The files and folders of `checkout` that `path` names, from its root: none inside another.
fn named(checkout: &Path, path: &str) -> Vec<String> {
    let mut names: Vec<&str> = path.split('/').collect();
    // Everything in a folder is that folder.
    while names.len() > 1 && names.last() == Some(&"**") {
        names.pop();
    }
    let mut found = BTreeSet::new();
    find(checkout, "", &names, &mut HashSet::new(), &mut found);
    let inside = |f: &str| f.match_indices('/').any(|(at, _)| found.contains(&f[..at]));
    found.iter().filter(|f| !inside(f)).cloned().collect()
}

/// Adds to `found` what `names`, the rest of a path, names in the folder `at` of `checkout`. A name with a star never
/// goes through a symlink, which could lead back up. `seen` has each folder already looked in, with how much of the path
/// was left, so the ways `**` can stand for the same folders are tried once.
fn find(checkout: &Path, at: &str, names: &[&str], seen: &mut HashSet<(String, usize)>, found: &mut BTreeSet<String>) {
    let Some((name, rest)) = names.split_first() else { return };
    if !seen.insert((at.to_string(), names.len())) {
        return;
    }
    let below = |n: &str| if at.is_empty() { n.to_string() } else { format!("{at}/{n}") };
    if !name.contains(['*', '?']) {
        let file = below(name);
        if checkout.join(&file).symlink_metadata().is_err() {
            return;
        }
        if rest.is_empty() {
            found.insert(file);
        } else {
            find(checkout, &file, rest, seen, found);
        }
        return;
    }
    if *name == "**" {
        find(checkout, at, rest, seen, found);
    }
    for e in std::fs::read_dir(checkout.join(at)).into_iter().flatten().flatten() {
        let (Ok(kind), Ok(n)) = (e.file_type(), e.file_name().into_string()) else { continue };
        // The checkout's own git folder is no command's.
        if at.is_empty() && n == ".git" {
            continue;
        }
        if *name == "**" {
            if kind.is_dir() {
                find(checkout, &below(&n), names, seen, found);
            }
        } else if crate::ci_paths::matches(name, &n) {
            if rest.is_empty() {
                found.insert(below(&n));
            } else if kind.is_dir() {
                find(checkout, &below(&n), rest, seen, found);
            }
        }
    }
}

/// Copies the file or folder `from` to `to`, unless it really is outside the checkout `real` (a symlink led there).
fn copy(real: &Path, from: &Path, to: &Path, links: &mut usize) -> Result<(), String> {
    let source = from.canonical().map_err(|e| e.to_string())?;
    if !crate::sys::within(&source, real) || source == real {
        return Err("it leads outside the checkout".into());
    }
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let kind = source.metadata().map_err(|e| e.to_string())?;
    if kind.is_dir() {
        copy_dir(real, &source, &source, to, links).map_err(|e| e.to_string())
    } else if kind.is_file() {
        copy_file(&source, to).map_err(|e| e.to_string())
    } else {
        Err("it isn't a file or a folder".into())
    }
}

/// Copies one file, over the one another path kept there: a clone is only made where there is no file. One it couldn't
/// copy whole doesn't stay.
fn copy_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if to.symlink_metadata().is_ok() {
        std::fs::remove_file(to)?;
    }
    std::fs::copy(from, to).map(drop).inspect_err(|_| {
        let _ = std::fs::remove_file(to);
    })
}

/// Copies the folder `from`, in the folder `top` a path named, with what's in it. A symlink stays one when it leads
/// somewhere in `top` without ever leaving it ([`stays_in`]); any other to a file of the checkout `real` becomes that
/// file, and the rest are left out, counted in `links`. What is neither a file, a folder nor a symlink (a socket) is left
/// out.
fn copy_dir(real: &Path, top: &Path, from: &Path, to: &Path, links: &mut usize) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let (kind, path, to) = (e.file_type()?, e.path(), to.join(e.file_name()));
        if kind.is_symlink() {
            let leads = path.canonical().ok();
            if leads.as_deref().is_some_and(|l| crate::sys::within(l, top)) && stays_in(top, from, &std::fs::read_link(&path)?, &mut 0).is_some() && link(&path, &to)? {
                continue;
            }
            match leads.filter(|l| crate::sys::within(l, real) && l.is_file()) {
                Some(file) => copy_file(&file, &to)?,
                None => *links += 1,
            }
        } else if kind.is_dir() {
            copy_dir(real, top, &path, &to, links)?;
        } else if kind.is_file() {
            copy_file(&path, &to)?;
        }
    }
    Ok(())
}

/// Where the symlink text `target` in the folder `at` leads, followed name by name (through other symlinks too), when no
/// step of it goes above `top`: one that climbs out and comes back in by name leads, from the copy, to the checkout
/// again, which the next CI run writes over. `hops`: the symlinks followed so far.
fn stays_in(top: &Path, at: &Path, target: &Path, hops: &mut usize) -> Option<PathBuf> {
    use std::path::Component;
    *hops += 1;
    if *hops > MAX_HOPS {
        return None;
    }
    let mut at = at.to_path_buf();
    for part in target.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir if at != top => {
                at.pop();
            }
            Component::Normal(name) => {
                let next = at.join(name);
                at = match std::fs::read_link(&next) {
                    Ok(target) => stays_in(top, &at, &target, hops)?,
                    Err(_) => next,
                };
            }
            _ => return None,
        }
    }
    Some(at)
}

/// Makes `to` the same symlink as `from`, when it is a relative one: whether it did. Never on Windows, where making one
/// takes a right most users don't have.
fn link(from: &Path, to: &Path) -> std::io::Result<bool> {
    let target: PathBuf = std::fs::read_link(from)?;
    if cfg!(windows) || target.is_absolute() {
        return Ok(false);
    }
    #[cfg(unix)]
    {
        if to.symlink_metadata().is_ok() {
            std::fs::remove_file(to)?;
        }
        std::os::unix::fs::symlink(&target, to)?;
    }
    #[cfg(not(unix))]
    let _ = to;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A checkout with these files, each holding its own path, and a folder to keep them in.
    fn checkout(files: &[&str]) -> (PathBuf, PathBuf) {
        let base = crate::testdir::for_this_test("ci-output");
        let work = base.join("work");
        for f in files {
            std::fs::create_dir_all(work.join(f).parent().unwrap()).unwrap();
            std::fs::write(work.join(f), f).unwrap();
        }
        (work, base.join("kept"))
    }

    /// Every file under `dir`, from it, sorted.
    fn files(dir: &Path) -> Vec<String> {
        fn walk(dir: &Path, at: &str, out: &mut Vec<String>) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let name = format!("{at}{}", e.file_name().to_str().unwrap());
                if e.file_type().unwrap().is_dir() { walk(&e.path(), &format!("{name}/"), out) } else { out.push(name) }
            }
        }
        let mut out = vec![];
        walk(dir, "", &mut out);
        out.sort();
        out
    }

    #[test]
    fn a_path_names_a_file_or_a_whole_folder_and_its_stars_what_they_match() {
        let (work, _) = checkout(&["target/debug/loft", "target/debug/deps/loft", "dist/index.html", "dist/js/a.js", "ios/One.app/Info", "ios/Two.app/Info", "ios/log.txt", "a/dist/x", "a/b/dist/dist/y", ".git/config", "top.txt"]);
        for (path, want) in [
            ("target/debug/loft", vec!["target/debug/loft"]),
            ("dist", vec!["dist"]),
            ("dist/**", vec!["dist"]),
            ("dist/*", vec!["dist/index.html", "dist/js"]),
            ("ios/*.app", vec!["ios/One.app", "ios/Two.app"]),
            ("**/dist", vec!["a/b/dist", "a/dist", "dist"]),
            ("a/**/dist/**", vec!["a/b/dist", "a/dist"]),
            ("*.txt", vec!["top.txt"]),
            ("**/lof?", vec!["target/debug/deps/loft", "target/debug/loft"]),
            ("**/config", vec![]),
            ("target/release/loft", vec![]),
            ("top.txt/x", vec![]),
        ] {
            assert_eq!(problem(path), None, "{path}");
            assert_eq!(named(&work, path), want, "{path}");
        }
    }

    #[test]
    fn a_path_outside_the_checkout_one_loft_cant_read_or_the_whole_checkout_says_what_is_wrong() {
        for (path, why) in [
            ("../dist", "can't have `.` or `..`"),
            ("dist/../../x", "can't have `.` or `..`"),
            ("/etc/passwd", "starts with `/`"),
            ("dist\\app.exe", "write `/` between folders"),
            ("dist/", "ends with `/`"),
            ("dist/[ab]", "brackets or braces"),
            ("", "is empty"),
            ("**", "the whole checkout"),
            ("*", "the whole checkout"),
            ("**/*", "the whole checkout"),
        ] {
            assert!(problem(path).is_some_and(|p| p.contains(why)), "{path:?}: {:?}", problem(path));
        }
    }

    #[test]
    fn what_a_path_names_is_copied_at_its_own_path_and_one_that_isnt_there_keeps_nothing() {
        let (work, kept) = checkout(&["target/debug/loft", "dist/index.html", "dist/js/a.js"]);
        assert_eq!(keep(&work, &kept, "target/debug/loft"), Output { files: vec!["target/debug/loft".into()], ..Output::of("target/debug/loft") });
        assert_eq!(keep(&work, &kept, "dist/**").files, ["dist"]);
        assert_eq!(keep(&work, &kept, "nope"), Output::of("nope"));
        assert_eq!(files(&kept), ["dist/index.html", "dist/js/a.js", "target/debug/loft"]);
        // Kept again (another command lists it too), it is as the checkout has it now.
        std::fs::write(work.join("target/debug/loft"), "newer").unwrap();
        keep(&work, &kept, "target/**/loft");
        assert_eq!(std::fs::read_to_string(kept.join("target/debug/loft")).unwrap(), "newer");
        // Written over in the checkout, as the next CI run does, the copy stays as it was.
        std::fs::write(work.join("target/debug/loft"), "the next run's").unwrap();
        assert_eq!(std::fs::read_to_string(kept.join("target/debug/loft")).unwrap(), "newer");
    }

    #[test]
    fn a_path_that_names_many_files_keeps_them_all_and_names_the_first() {
        let names: Vec<String> = (0..25).map(|i| format!("out/{i:02}.js")).collect();
        let (work, kept) = checkout(&names.iter().map(String::as_str).collect::<Vec<_>>());
        let out = keep(&work, &kept, "out/*.js");
        assert_eq!((out.files.len(), out.more, out.files[0].as_str()), (20, 5, "out/00.js"));
        assert_eq!(files(&kept), names);
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_never_brings_anything_from_outside_the_checkout_and_one_inside_a_kept_folder_stays_one() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let (work, kept) = checkout(&["app/bin/run", "shared/lib.js", "shared/more/x"]);
        std::fs::set_permissions(work.join("app/bin/run"), std::fs::Permissions::from_mode(0o755)).unwrap();
        let secret = work.parent().unwrap().join("secret");
        std::fs::create_dir_all(&secret).unwrap();
        std::fs::write(secret.join("key"), "secret").unwrap();
        for (target, at) in [("bin/run", "app/current"), ("../shared/lib.js", "app/lib.js"), ("../shared/more", "app/more"), ("../../secret/key", "app/key"), ("nowhere", "app/dangling"), ("../secret", "out"), ("../secret/key", "key")] {
            symlink(target, work.join(at)).unwrap();
        }
        symlink(&secret, work.join("app/secrets")).unwrap();
        let out = keep(&work, &kept, "app");
        assert_eq!((out.files, out.links, out.error), (vec!["app".to_string()], 4, None), "more, key, dangling and secrets left out");
        assert_eq!(files(&kept), ["app/bin/run", "app/current", "app/lib.js"]);
        assert_eq!(std::fs::read_link(kept.join("app/current")).unwrap(), Path::new("bin/run"));
        assert_eq!(std::fs::read_to_string(kept.join("app/lib.js")).unwrap(), "shared/lib.js", "the file itself, which isn't in the folder");
        assert_eq!(kept.join("app/bin/run").metadata().unwrap().permissions().mode() & 0o111, 0o111, "the app still runs");
        for path in ["out", "out/key", "key"] {
            let out = keep(&work, &kept, path);
            assert_eq!((out.files.len(), out.error.as_deref()), (0, Some(format!("`{path}`: it leads outside the checkout").as_str())), "{path}");
        }
        assert_eq!(files(&kept).len(), 3, "nothing of it was copied");
    }

    /// A symlink whose text climbs out of the kept folder and comes back in by name would lead, from the copy, to the
    /// checkout's file, which the next CI run writes over.
    #[cfg(unix)]
    #[test]
    fn a_symlink_that_climbs_out_of_the_kept_folder_and_back_in_never_leads_to_the_checkout_from_the_copy() {
        use std::os::unix::fs::symlink;
        let (work, kept) = checkout(&["app/bin/run", "app/lib/a/x"]);
        // The copy is as deep as Loft's own: `../work/app` of it is the checkout's.
        for (target, at) in [
            ("../../work/app/bin/run", "app/climbs"),
            ("../../work/app/lib", "app/climbs_to_a_folder"),
            ("climbs", "app/through"),
            ("climbs_to_a_folder/a/x", "app/through_a_folder"),
            ("../../../work/app/bin/run", "app/bin/deeper"),
            ("../app/bin/run", "app/by_name"),
            ("bin/../lib/a/../../bin/run", "app/inside"),
            ("inside", "app/through_inside"),
            ("../../bin/run", "app/lib/a/up"),
        ] {
            symlink(target, work.join(at)).unwrap();
        }
        let out = keep(&work, &kept, "app");
        assert_eq!((out.links, out.error), (1, None), "only the folder's is left out");
        std::fs::write(work.join("app/bin/run"), "the next run's").unwrap();
        std::fs::write(work.join("app/lib/a/x"), "the next run's").unwrap();
        let link = |f: &str| kept.join("app").join(f).symlink_metadata().unwrap().file_type().is_symlink();
        for (f, stays, holds) in [
            ("climbs", false, "app/bin/run"),
            ("through", false, "app/bin/run"),
            ("through_a_folder", false, "app/lib/a/x"),
            ("bin/deeper", false, "app/bin/run"),
            ("by_name", false, "app/bin/run"),
            ("inside", true, "app/bin/run"),
            ("through_inside", true, "app/bin/run"),
            ("lib/a/up", true, "app/bin/run"),
        ] {
            assert_eq!((link(f), std::fs::read_to_string(kept.join("app").join(f)).unwrap().as_str()), (stays, holds), "{f}");
        }
        assert!(kept.join("app/climbs_to_a_folder").symlink_metadata().is_err());
    }

    /// Where on the disk the first byte of `path` is.
    #[cfg(target_os = "macos")]
    fn on_disk(path: &Path) -> i64 {
        use std::os::fd::AsRawFd;
        let f = std::fs::File::open(path).unwrap();
        f.sync_all().unwrap();
        // SAFETY: a zeroed log2phys is a valid one, and the file stays open for the call.
        unsafe {
            let mut at: libc::log2phys = std::mem::zeroed();
            at.l2p_contigbytes = 4096;
            assert_eq!(libc::fcntl(f.as_raw_fd(), libc::F_LOG2PHYS_EXT, &mut at), 0, "{}", std::io::Error::last_os_error());
            at.l2p_devoffset
        }
    }

    /// #859: on APFS the copy is a clone, whose data is the checkout's own blocks, so only metadata is written.
    #[cfg(target_os = "macos")]
    #[test]
    fn on_macos_a_copy_shares_the_checkouts_data_instead_of_writing_it_again() {
        let (work, kept) = checkout(&["dist/a.js"]);
        let big = vec![7u8; 8 * 1024 * 1024];
        std::fs::write(work.join("app"), &big).unwrap();
        std::fs::write(work.join("dist/big.js"), &big).unwrap();
        for f in ["app", "dist"] {
            assert_eq!(keep(&work, &kept, f).error, None);
        }
        for f in ["app", "dist/big.js"] {
            assert_eq!(on_disk(&kept.join(f)), on_disk(&work.join(f)), "{f} shares its blocks");
        }
        std::fs::write(work.join("plain"), &big).unwrap();
        assert_ne!(on_disk(&work.join("plain")), on_disk(&work.join("app")), "a file written again has blocks of its own");
    }
}
