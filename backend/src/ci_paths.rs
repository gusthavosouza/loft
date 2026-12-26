//! The `paths` of a CI recipe's check (docs/loft-ci.md): the files it covers, as patterns read from the repo's root. A
//! ticket's CI run skips the check when no file its branch changed is in them. Pure, with a small syntax on purpose: a
//! pattern Loft would read otherwise than its writer meant would skip a check that had to run, so anything it doesn't know
//! is refused ([`problem`]) rather than taken literally.
//!
//! - `*` stands for any characters inside a name, `?` for one, `**` alone between `/` for any folders, none too.
//! - A pattern whose last name has neither covers the file of that path, or everything in the folder of that path.

/// What's wrong with `pattern`, as the end of "`test` has the path `…`, …": None when Loft can read it.
pub fn problem(pattern: &str) -> Option<String> {
    let names: Vec<&str> = pattern.split('/').collect();
    Some(match pattern {
        "" => "which is empty".into(),
        p if p.trim() != p => "which starts or ends with a space".into(),
        p if p.chars().any(char::is_control) => "which has a control character".into(),
        p if p.contains('\\') => "which has a `\\`: write `/` between folders".into(),
        p if p.starts_with('!') => "but a path can't start with `!`: list only what the check covers".into(),
        p if p.contains(['[', ']', '{', '}']) => "but only `*`, `**` and `?` are special in a path: write `*` in place of the part with brackets or braces".into(),
        p if p.starts_with('/') => "which starts with `/`: paths are read from the repo's root, so leave it out".into(),
        p if p.ends_with('/') => format!("which ends with `/`: write `{p}**` for everything in the folder"),
        _ if names.contains(&"") => "which has two `/` in a row".into(),
        _ if names.iter().any(|n| matches!(*n, "." | "..")) => "but a path can't have `.` or `..`: write it from the repo's root".into(),
        _ if names.iter().any(|n| n.contains("**") && *n != "**") => "but `**` stands for whole folders: write it alone between `/`, like `backend/**`".into(),
        _ => return None,
    })
}

/// Whether `pattern` (one with no [`problem`]) covers `file`, a path from the repo's root.
pub fn covers(pattern: &str, file: &str) -> bool {
    let mut names: Vec<&str> = pattern.split('/').collect();
    if names.last().is_some_and(|n| !n.contains(['*', '?'])) {
        // The file of that path, or what's in the folder of that path: `**` stands for no folder too.
        names.push("**");
    }
    let file: Vec<&str> = file.split('/').collect();
    wild(&names, &file, |n| *n == "**", |n, f| matches(n, f))
}

/// Whether `name`, one name of a pattern (never `**`), matches `text`, one name of a path.
pub fn matches(name: &str, text: &str) -> bool {
    let (n, t): (Vec<char>, Vec<char>) = (name.chars().collect(), text.chars().collect());
    wild(&n, &t, |c| *c == '*', |c, x| *c == '?' || c == x)
}

/// Whether `pattern` matches all of `text`, item by item (`same`), its items that are `any` standing for any number of
/// them, none too. Only the last `any` met is ever tried again, so it takes at most their two lengths multiplied.
fn wild<T>(pattern: &[T], text: &[T], any: impl Fn(&T) -> bool, same: impl Fn(&T, &T) -> bool) -> bool {
    let (mut p, mut t) = (0, 0);
    // The last `any`, and the first item it doesn't stand for yet.
    let mut last: Option<(usize, usize)> = None;
    while t < text.len() {
        if pattern.get(p).is_some_and(&any) {
            last = Some((p, t));
            p += 1;
        } else if pattern.get(p).is_some_and(|x| same(x, &text[t])) {
            (p, t) = (p + 1, t + 1);
        } else if let Some((at, from)) = last {
            last = Some((at, from + 1));
            (p, t) = (at + 1, from + 1);
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(any)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_covers_the_files_its_stars_stand_for_and_a_plain_one_its_file_or_everything_in_its_folder() {
        for (pattern, yes, no) in [
            ("backend/**", vec!["backend/a.rs", "backend/src/deep/a.rs", "backend"], vec!["backends/a.rs", "web/backend/a.rs", "Backend/a.rs"]),
            ("Cargo.lock", vec!["Cargo.lock"], vec!["backend/Cargo.lock", "Cargo.lock.bak"]),
            ("backend", vec!["backend", "backend/src/a.rs"], vec!["backend2/a.rs", "x/backend/a.rs"]),
            ("backend/*", vec!["backend/a.rs"], vec!["backend/src/a.rs", "backend"]),
            ("*.md", vec!["README.md", ".md"], vec!["docs/a.md", "README.mdx"]),
            ("**/*.md", vec!["README.md", "docs/deep/a.md"], vec!["docs/a.txt"]),
            ("packages/*/src/**", vec!["packages/ui/src/a.ts"], vec!["packages/src/a.ts", "packages/ui/lib/src/a.ts"]),
            ("a/**/b/*.rs", vec!["a/b/x.rs", "a/1/2/b/x.rs", "a/b/b/x.rs"], vec!["a/b/c/x.rs", "b/x.rs"]),
            ("v?/api", vec!["v1/api", "vé/api/x.json"], vec!["v12/api", "v/api"]),
            ("**", vec!["a", "a/b"], vec![]),
            ("docs/a b.md", vec!["docs/a b.md"], vec!["docs/a"]),
        ] {
            assert_eq!(problem(pattern), None, "{pattern}");
            for f in yes {
                assert!(covers(pattern, f), "{pattern} covers {f}");
            }
            for f in no {
                assert!(!covers(pattern, f), "{pattern} doesn't cover {f}");
            }
        }
    }

    #[test]
    fn a_path_loft_would_read_otherwise_than_written_says_what_is_wrong() {
        for (pattern, why) in [
            ("", "is empty"),
            (" backend/**", "starts or ends with a space"),
            ("backend\n/**", "control character"),
            ("backend\\**", "write `/` between folders"),
            ("!docs/**", "can't start with `!`"),
            ("web/*.{ts,tsx}", "brackets or braces"),
            ("web/[a-z]/x", "brackets or braces"),
            ("/backend/**", "starts with `/`"),
            ("backend/", "write `backend/**` for everything in the folder"),
            ("a//b", "two `/` in a row"),
            ("./backend/**", "can't have `.` or `..`"),
            ("../x", "can't have `.` or `..`"),
            ("backend/**.rs", "write it alone between `/`"),
        ] {
            assert!(problem(pattern).is_some_and(|p| p.contains(why)), "{pattern:?}: {:?}", problem(pattern));
        }
    }

    #[test]
    fn a_path_with_many_stars_takes_no_time() {
        let started = std::time::Instant::now();
        assert!(!covers(&format!("{}x", "**/".repeat(3000)), &"a/".repeat(3000)));
        assert!(!covers(&"*a".repeat(2000), &"a".repeat(1999)));
        assert!(started.elapsed() < std::time::Duration::from_secs(5), "{:?}", started.elapsed());
    }
}
