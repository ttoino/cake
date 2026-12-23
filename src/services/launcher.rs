//! Application launcher: read `.desktop` files from XDG data dirs and
//! fuzzy-search them. Uses no external crate — `.desktop` files are INI-like
//! and trivial to parse. `nucleo-matcher` can slot in later for better fuzzy
//! matching.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppEntry {
    pub name: String,
    pub exec: String,
    pub icon: String,
    pub desktop_file_path: String,
    /// `true` if the entry is a terminal app (needs a terminal to run).
    pub terminal: bool,
    /// Semicolon-separated `Categories` from the desktop entry.
    pub categories: Vec<String>,
}

fn parse_desktop_file(path: &Path) -> Option<AppEntry> {
    let content = std::fs::read_to_string(path).ok()?;
    let mut in_desktop_entry = false;
    let mut name = String::new();
    let mut exec = String::new();
    let mut icon = String::new();
    let mut terminal = false;
    let mut no_display = false;
    let mut type_ = String::new();
    let mut categories = Vec::new();

    for line in content.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_desktop_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_desktop_entry {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            match key.trim() {
                "Name" => name = value.trim().to_string(),
                "Exec" => exec = value.trim().to_string(),
                "Icon" => icon = value.trim().to_string(),
                "Terminal" => terminal = value.trim() == "true",
                "NoDisplay" => no_display = value.trim() == "true",
                "Type" => type_ = value.trim().to_string(),
                "Categories" => {
                    categories = value
                        .trim()
                        .split(';')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                }
                _ => {}
            }
        }
    }

    if no_display || type_ != "Application" || exec.is_empty() || name.is_empty() {
        return None;
    }

    Some(AppEntry {
        name,
        exec,
        icon,
        desktop_file_path: path.to_string_lossy().to_string(),
        terminal,
        categories,
    })
}

/// Return all application `.desktop` entries from XDG data dirs.
pub fn collect_apps() -> Vec<AppEntry> {
    let mut dirs = vec![
        PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".local/share/applications"),
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
    ];
    // Also $XDG_DATA_DIRS
    if let Ok(xdg) = std::env::var("XDG_DATA_DIRS") {
        for d in xdg.split(':') {
            if !d.is_empty() {
                dirs.push(PathBuf::from(d).join("applications"));
            }
        }
    }

    let mut apps = Vec::new();
    let mut seen_paths = std::collections::HashSet::new();
    // Earlier dirs take precedence (first match wins).
    for dir in &dirs {
        if !dir.is_dir() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "desktop") {
                continue;
            }
            let key = path.to_string_lossy().to_string();
            if seen_paths.contains(&key) {
                continue;
            }
            seen_paths.insert(key);
            if let Some(app) = parse_desktop_file(&path) {
                apps.push(app);
            }
        }
    }
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps
}

/// Simple substring search (case-insensitive). `nucleo-matcher` can slot in
/// later for proper fuzzy ranking.
pub fn search<'a>(apps: &'a [AppEntry], query: &str) -> Vec<&'a AppEntry> {
    let q = query.to_lowercase();
    let mut results: Vec<&AppEntry> = if q.is_empty() {
        apps.iter().collect()
    } else {
        apps.iter()
            .filter(|a| a.name.to_lowercase().contains(&q))
            .collect()
    };
    // Sort starts-with matches first, then alphabetically.
    results.sort_by(|a, b| {
        let a_starts = a.name.to_lowercase().starts_with(&q);
        let b_starts = b.name.to_lowercase().starts_with(&q);
        b_starts
            .cmp(&a_starts)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    results
}

/// Launch a `.desktop` application through `uwsm` so it is properly
/// detached from the bar process.
///
/// Mirrors the old AGS implementation:
/// `setsid uwsm app [-T] <desktop-file>`
pub fn launch(app: &AppEntry) -> anyhow::Result<()> {
    let use_terminal = app.terminal || app.categories.iter().any(|c| c == "ConsoleOnly");

    let mut args = vec!["uwsm", "app"];
    if use_terminal {
        args.push("-T");
    }
    args.push(&app.desktop_file_path);

    let mut child = std::process::Command::new("setsid")
        .args(&args)
        .stdin(std::process::Stdio::null())
        .spawn()
        .map_err(|e| anyhow::anyhow!("failed to spawn setsid uwsm app: {e}"))?;

    // Reap the child in the background so it doesn't become a zombie while
    // the bar keeps running.
    std::thread::spawn(move || {
        let _ = child.wait();
    });

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str) -> AppEntry {
        AppEntry {
            name: name.to_string(),
            exec: "exec".to_string(),
            icon: "icon".to_string(),
            desktop_file_path: "/dev/null".to_string(),
            terminal: false,
            categories: Vec::new(),
        }
    }

    #[test]
    fn search_empty_query_returns_all_sorted_by_name() {
        let apps = vec![app("Firefox"), app("Files"), app("Terminal")];
        let results = search(&apps, "");
        assert_eq!(results.len(), 3);
        assert_eq!(results[0].name, "Files");
        assert_eq!(results[1].name, "Firefox");
        assert_eq!(results[2].name, "Terminal");
    }

    #[test]
    fn search_is_case_insensitive_and_prefers_prefix() {
        let apps = vec![app("Firefox"), app("Bonfire"), app("Fireplace")];
        let results = search(&apps, "fire");
        assert_eq!(results.len(), 3);
        assert_eq!(results[0].name, "Firefox"); // starts-with, alphabetical first
        assert_eq!(results[1].name, "Fireplace"); // starts-with
        assert_eq!(results[2].name, "Bonfire"); // contains
    }

    #[test]
    fn parse_desktop_file_filters_no_display_and_wrong_type() {
        let dir = std::env::temp_dir().join(format!("cake-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.desktop");
        std::fs::write(
            &path,
            "[Desktop Entry]\nName=Hidden App\nExec=hidden\nType=Application\nNoDisplay=true\n",
        )
        .unwrap();
        assert!(parse_desktop_file(&path).is_none());

        let path = dir.join("dir.desktop");
        std::fs::write(
            &path,
            "[Desktop Entry]\nName=My Dir\nType=Directory\n\n[Desktop Entry]\nName=Real App\nExec=real\nType=Application\nIcon=real\nTerminal=true\nCategories=System;ConsoleOnly;\n",
        )
        .unwrap();
        let app = parse_desktop_file(&path).unwrap();
        assert_eq!(app.name, "Real App");
        assert!(app.terminal);
        assert_eq!(app.icon, "real");
        assert_eq!(app.categories, vec!["System", "ConsoleOnly"]);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
