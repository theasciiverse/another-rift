//! Finding the player's copy of the game, and unpacking it from an installer.
//!
//! Another Rift ships no game data. The player's own 20th Anniversary
//! Edition is looked for where GOG and Steam install it, and `--install
//! FILE` unpacks the game folder from GOG's Linux installer (a zip behind
//! a shell script) or, with innoextract on the PATH, from GOG's Windows
//! installer, into Another Rift's own data folder.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The file that marks the game folder.
const MARK: &str = "DAT/FILE024.DAT";

/// Another Rift's own data folder: $XDG_DATA_HOME/another-rift, else
/// ~/.local/share/another-rift (on Windows %APPDATA%\another-rift).
pub fn own_dir() -> Option<PathBuf> {
    if let Some(x) = std::env::var_os("XDG_DATA_HOME") {
        return Some(PathBuf::from(x).join("another-rift"));
    }
    if cfg!(windows) {
        if let Some(a) = std::env::var_os("APPDATA") {
            return Some(PathBuf::from(a).join("another-rift"));
        }
    }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share/another-rift"))
}

pub fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from)
}

/// Where a game folder outside our own is remembered: one line, its path.
fn pointer() -> Option<PathBuf> {
    own_dir().map(|d| d.join("game-folder.txt"))
}

/// The game folder the player gave on the first screen, if any.
pub fn remembered() -> Option<PathBuf> {
    let t = fs::read_to_string(pointer()?).ok()?;
    Some(PathBuf::from(t.trim_end_matches(['\r', '\n']))).filter(|p| !p.as_os_str().is_empty())
}

/// The installed game: our own folder, the remembered one, then the places
/// GOG and Steam use.
pub fn find_installed() -> Option<PathBuf> {
    own_dir().into_iter().chain(remembered()).chain(store_dirs()).find_map(|d| find_root(&d, 4))
}

/// GOG installers of the game in the usual download places, the Linux ones
/// (which need nothing else to unpack) first.
pub fn installers() -> Vec<PathBuf> {
    let Some(h) = home() else { return Vec::new() };
    let mut out: Vec<(bool, PathBuf)> = Vec::new();
    for dir in [h.join("Downloads"), h.join("Desktop"), h] {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().to_lowercase();
            let exe = n.ends_with(".exe");
            if n.contains("another_world") && (exe || n.ends_with(".sh")) && e.path().is_file() {
                out.push((exe, e.path()));
            }
        }
    }
    out.sort();
    out.into_iter().map(|(_, p)| p).collect()
}

/// What the player gave on the first screen: an installer is unpacked, a
/// folder with the game in it is remembered.
pub fn add(path: &Path) -> Result<PathBuf, String> {
    if path.is_file() {
        return install(path);
    }
    if !path.is_dir() {
        return Err(format!("{}: no such file or folder", path.display()));
    }
    let root = find_root(path, 4).ok_or_else(|| format!("no Another World, 20th Anniversary Edition, in {}", path.display()))?;
    let root = root.canonicalize().unwrap_or(root);
    let p = pointer().ok_or("no home folder to remember it in")?;
    if let Some(d) = p.parent() {
        fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    fs::write(&p, format!("{}\n", root.display())).map_err(|e| format!("{}: {e}", p.display()))?;
    log::info!("game folder {} remembered in {}", root.display(), p.display());
    Ok(root)
}

/// The folder holding DAT/FILE024.DAT at or below `dir`, at most `depth`
/// levels down.
pub fn find_root(dir: &Path, depth: u32) -> Option<PathBuf> {
    if dir.join(MARK).is_file() {
        return Some(dir.to_path_buf());
    }
    if depth == 0 {
        return None;
    }
    let mut subs: Vec<PathBuf> = fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    subs.sort();
    subs.iter().find_map(|s| find_root(s, depth - 1))
}

/// Steam library folders: the default one plus those in libraryfolders.vdf.
fn steam_libraries() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(h) = std::env::var_os("HOME").map(PathBuf::from) {
        roots.push(h.join(".steam/steam"));
        roots.push(h.join(".local/share/Steam"));
        roots.push(h.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"));
        roots.push(h.join("Library/Application Support/Steam"));
    }
    if cfg!(windows) {
        roots.push(PathBuf::from(r"C:\Program Files (x86)\Steam"));
        roots.push(PathBuf::from(r"C:\Program Files\Steam"));
    }
    let mut libs = Vec::new();
    for r in roots {
        if !r.is_dir() {
            continue;
        }
        libs.push(r.clone());
        // "path"		"/mnt/games/SteamLibrary"
        if let Ok(vdf) = fs::read_to_string(r.join("steamapps/libraryfolders.vdf")) {
            for line in vdf.lines() {
                let parts: Vec<&str> = line.split('"').collect();
                if parts.len() >= 4 && parts[1] == "path" {
                    libs.push(PathBuf::from(parts[3].replace("\\\\", "\\")));
                }
            }
        }
    }
    libs.sort();
    libs.dedup();
    libs
}

/// Where GOG and Steam put the game, for the search.
pub fn store_dirs() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let named = |dir: &Path, out: &mut Vec<PathBuf>| {
        if let Ok(rd) = fs::read_dir(dir) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_lowercase();
                if n.contains("another world") || n.contains("another_world") || n.contains("anotherworld") {
                    out.push(e.path());
                }
            }
        }
    };
    if let Some(h) = std::env::var_os("HOME").map(PathBuf::from) {
        named(&h.join("GOG Games"), &mut out);
        named(&h.join("Games"), &mut out);
    }
    if cfg!(windows) {
        named(Path::new(r"C:\GOG Games"), &mut out);
        named(Path::new(r"C:\Program Files (x86)\GOG Galaxy\Games"), &mut out);
    }
    for lib in steam_libraries() {
        named(&lib.join("steamapps/common"), &mut out);
    }
    out
}

/// Unpacks the game folder from an installer into Another Rift's own
/// data folder; returns where it went.
pub fn install(file: &Path) -> Result<PathBuf, String> {
    let dest = own_dir().ok_or("no home folder to install into")?.join("game");
    let is_exe = file.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"));
    if is_exe {
        install_inno(file, &dest)?;
    } else {
        install_zip(file, &dest)?;
    }
    if !dest.join(MARK).is_file() {
        return Err(format!("unpacked, but {} has no {MARK}", dest.display()));
    }
    Ok(dest)
}

/// Puts a finished unpack in place of `dest`.
fn swap_in(from: &Path, dest: &Path) -> Result<(), String> {
    let _ = fs::remove_dir_all(dest);
    fs::rename(from, dest).map_err(|e| format!("{}: {e}", dest.display()))
}

/// GOG's Linux installer: a zip after a shell script. The game folder is
/// the one holding DAT/FILE024.DAT (data/noarch/game/game/ in GOG's).
fn install_zip(file: &Path, dest: &Path) -> Result<(), String> {
    let f = fs::File::open(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut zip = zip::ZipArchive::new(f).map_err(|e| format!("{}: not an installer this can read ({e})", file.display()))?;
    let prefix = (0..zip.len())
        .filter_map(|i| zip.name_for_index(i).and_then(|n| n.ok()).map(|n| n.to_string()))
        .find_map(|n: String| n.strip_suffix(MARK).map(|p| p.to_string()))
        .ok_or_else(|| format!("{}: no Another World game folder inside (looked for {MARK})", file.display()))?;
    // unpacked beside, then moved in: a full disk halfway leaves no half game
    let tmp = dest.with_file_name("unpack.tmp");
    let _ = fs::remove_dir_all(&tmp);
    let mut count = 0;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = entry.enclosed_name() else { continue };
        let Ok(rel) = rel.strip_prefix(&prefix) else { continue };
        let rel = rel.to_path_buf();
        if entry.is_dir() || rel.as_os_str().is_empty() {
            continue;
        }
        let out = tmp.join(&rel);
        if let Some(p) = out.parent() {
            fs::create_dir_all(p).map_err(|e| format!("{}: {e}", p.display()))?;
        }
        let mut w = fs::File::create(&out).map_err(|e| format!("{}: {e}", out.display()))?;
        io::copy(&mut entry, &mut w).map_err(|e| format!("{}: {e}", out.display()))?;
        count += 1;
    }
    swap_in(&tmp, dest)?;
    log::info!("installed {count} files from {} into {}", file.display(), dest.display());
    Ok(())
}

/// GOG's Windows installer (Inno Setup), through innoextract.
fn install_inno(file: &Path, dest: &Path) -> Result<(), String> {
    let tmp = dest.with_file_name("unpack.tmp");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    let st = std::process::Command::new("innoextract")
        .arg("--silent")
        .arg("--output-dir")
        .arg(&tmp)
        .arg(file)
        .output()
        .map_err(|_| "GOG's Windows installer needs innoextract (https://constexpr.org/innoextract/); \
                      or give the Linux installer (.sh), or the installed game folder with --data"
            .to_string())?;
    if !st.status.success() {
        log::warn!("innoextract: {}", String::from_utf8_lossy(&st.stderr));
        return Err(format!("innoextract could not unpack {}", file.display()));
    }
    let root = find_root(&tmp, 4).ok_or("no Another World game folder in the installer")?;
    swap_in(&root, dest)?;
    let _ = fs::remove_dir_all(&tmp);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_game_folder_below() {
        let t = std::env::temp_dir().join(format!("ar-find-{}", std::process::id()));
        let g = t.join("Another World/game/game");
        fs::create_dir_all(g.join("DAT")).unwrap();
        fs::write(g.join(MARK), b"x").unwrap();
        assert_eq!(find_root(&t, 4), Some(g));
        assert_eq!(find_root(&t, 1), None);
        fs::remove_dir_all(&t).unwrap();
    }

    /// A shell script with a zip behind it, as GOG's is, replaces an older
    /// unpack whole; a file that is no installer changes nothing.
    #[test]
    fn unpacks_a_zip_behind_a_script() {
        use std::io::Write;
        let t = std::env::temp_dir().join(format!("ar-zip-{}", std::process::id()));
        let dest = t.join("own/game");
        fs::create_dir_all(&dest).unwrap();
        fs::write(dest.join("old"), b"x").unwrap();
        let mut z = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
        z.start_file("data/noarch/game/game/DAT/FILE024.DAT", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(b"code").unwrap();
        let mut sh = b"#!/bin/sh\nexit\n".to_vec();
        sh.extend(z.finish().unwrap().into_inner());
        let file = t.join("gog_another_world.sh");
        fs::write(&file, sh).unwrap();
        install_zip(&file, &dest).unwrap();
        assert_eq!(fs::read(dest.join(MARK)).unwrap(), b"code");
        assert!(!dest.join("old").exists());
        fs::write(&file, b"not a zip").unwrap();
        assert!(install_zip(&file, &dest).is_err());
        assert!(dest.join(MARK).is_file());
        fs::remove_dir_all(&t).unwrap();
    }
}
