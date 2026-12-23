//! World-list operations. Metadata edits preserve every other NBT field;
//! backups use vanilla's ZIP layout and never include the session lock.
use crate::save::{read_dat, write_dat};
use chromium_world::nbt::Tag;
use std::{
    io,
    path::{Path, PathBuf},
};
// session_io is std::fs natively and the journaled browser file store in wasm.
use chromium_core::session_io as fs;

fn world_path(saves: &Path, folder: &str) -> crate::Result<PathBuf> {
    if Path::new(folder).components().count() != 1
        || !matches!(
            Path::new(folder).components().next(),
            Some(std::path::Component::Normal(_))
        )
    {
        return Err("Invalid world folder".into());
    }
    let path = saves.join(folder);
    if !chromium_core::path_status::is_dir(&(fs::symlink_metadata(&path)?)) {
        return Err("World folder is not a directory".into());
    }
    Ok(path)
}

pub fn rename(saves: &Path, folder: &str, name: &str) -> crate::Result<()> {
    let path = world_path(saves, folder)?.join("level.dat");
    let mut root = read_dat(&path).ok_or("Could not read level.dat")?;
    let Some(Tag::Compound(data)) = root.get_mut("Data") else {
        return Err("Missing level data".into());
    };
    data.insert("LevelName".into(), Tag::String(name.trim().into()));
    write_dat(&path, root)
}

pub(super) fn reset_icon(saves: &Path, folder: &str) -> crate::Result<()> {
    fs::remove_file(world_path(saves, folder)?.join("icon.png"))?;
    Ok(())
}

/// `LevelStorageAccess.deleteLevel`. The world's
/// session lock is taken first, so a world open in this or another instance is
/// refused rather than pulled from under it; everything but the lock goes,
/// then the lock is released and removed with the folder. A failed pass (a
/// file briefly held by a virus scanner, say) is retried up to five times,
/// half a second apart, as vanilla does. Only the named folder directly in
/// `saves` is touched: symbolic links inside it are removed, never followed.
pub fn delete(saves: &Path, folder: &str) -> crate::Result<()> {
    let world = world_path(saves, folder)?;
    let lock = crate::save::SessionLock::acquire(&world)?;
    let lock_path = world.join("session.lock");
    log::info!("Deleting level {folder}");
    for attempt in 1.. {
        match remove_contents(&world, &lock_path) {
            Ok(()) => break,
            Err(e) if attempt >= 5 => return Err(e.into()),
            Err(e) => {
                log::warn!("Failed to delete {}: {e}", world.display());
                chromium_threads::thread::sleep(web_time::Duration::from_millis(500));
            }
        }
    }
    drop(lock);
    match fs::remove_file(&lock_path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    fs::remove_dir(&world)?;
    Ok(())
}

fn remove_contents(world: &Path, lock: &Path) -> io::Result<()> {
    for entry in chromium_core::session_io::read_dir(world)? {
        let entry = entry?;
        let path = entry.path();
        if path == lock {
            continue;
        }
        // `file_type` does not follow links, and `remove_dir_all` never does.
        if chromium_core::path_status::is_dir(&(entry.file_type()?)) {
            fs::remove_dir_all(&path)?;
        } else {
            fs::remove_file(&path)?;
        }
    }
    Ok(())
}

pub fn backups_path(saves: &Path) -> PathBuf {
    saves.parent().unwrap_or(saves).join("backups")
}

pub(super) fn open_folder(path: &Path) -> crate::Result<()> {
    fs::create_dir_all(path)?;
    let path = fs::canonicalize(path)?;
    let program = if cfg!(target_os = "windows") {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    // Reap the desktop opener without blocking the UI thread.
    let mut child = std::process::Command::new(program)
        .arg(path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    chromium_threads::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

pub fn backup(saves: &Path, folder: &str) -> crate::Result<u64> {
    backup_file(saves, folder).map(|(_, bytes)| bytes)
}

/// [`backup`], saying which file it made.
pub(super) fn backup_file(saves: &Path, folder: &str) -> crate::Result<(PathBuf, u64)> {
    let world = world_path(saves, folder)?;
    let backups = backups_path(saves);
    fs::create_dir_all(&backups)?;
    let base = format!(
        "{}_{}",
        chrono::Local::now().format("%Y-%m-%d_%H-%M-%S"),
        folder
    );
    let mut index = 0;
    let (path, file) = loop {
        let name = if index == 0 {
            format!("{base}.zip")
        } else {
            format!("{base} ({index}).zip")
        };
        let path = backups.join(name);
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => break (path, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => index += 1,
            Err(e) => return Err(e.into()),
        }
    };
    let result = (|| {
        let mut zip = zip::ZipWriter::new(file);
        write_tree(&mut zip, &world, &world, folder)?;
        Ok(zip.finish()?.metadata()?.len())
    })();
    match result {
        Ok(bytes) => Ok((path, bytes)),
        Err(e) => {
            let _ = fs::remove_file(path);
            Err(e)
        }
    }
}

/// The newest backup of a world, by the date its name begins with.
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
pub(super) fn newest_backup(saves: &Path, folder: &str) -> Option<PathBuf> {
    let end = format!("_{folder}.zip");
    chromium_core::session_io::read_dir(backups_path(saves))
        .ok()?
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(&end))
        .map(|e| e.path())
        .max()
}

/// A world from a zip (a backup, another computer's save, one of our other versions) as a new world: never over an
/// existing one. The folder name of the new world.
pub fn import(saves: &Path, file_name: &str, bytes: &[u8]) -> crate::Result<String> {
    let mut zip = zip::ZipArchive::new(io::Cursor::new(bytes))?;
    // The level.dat closest to the root says where the world begins.
    let root = zip
        .file_names()
        .filter_map(|n| n.strip_suffix("level.dat"))
        .filter(|n| n.is_empty() || n.ends_with('/'))
        .min_by_key(|n| n.matches('/').count())
        .ok_or("There is no world in it (no level.dat)")?
        .to_owned();
    let wanted = root
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| file_name.trim_end_matches(".zip"));
    let wanted: String = wanted
        .chars()
        .map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c })
        .take(80)
        .collect();
    let wanted = match wanted.trim().trim_matches('.') {
        "" => "Imported World",
        name => name,
    };
    fs::create_dir_all(saves)?;
    let mut folder = wanted.to_owned();
    let mut index = 1;
    while chromium_core::session_io::exists(saves.join(&folder)) {
        folder = format!("{wanted} ({index})");
        index += 1;
    }
    let world = saves.join(&folder);
    let result = (|| {
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i)?;
            // `enclosed_name`: nothing outside the world's own folder.
            let Some(path) = entry.enclosed_name() else {
                continue;
            };
            let Ok(relative) = path.strip_prefix(&root) else {
                continue;
            };
            if entry.is_dir()
                || relative.as_os_str().is_empty()
                || relative == Path::new("session.lock")
            {
                continue;
            }
            let target = world.join(relative);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut data = Vec::new();
            io::Read::read_to_end(&mut entry, &mut data)?;
            chromium_core::session_io::write(target, data)?;
        }
        if read_dat(&world.join("level.dat")).is_none()
            && read_dat(&world.join("level.dat_old")).is_none()
        {
            return Err("Its level.dat can't be read".into());
        }
        Ok(())
    })();
    if let Err(e) = result {
        let _ = fs::remove_dir_all(&world);
        return Err(e);
    }
    Ok(folder)
}

fn write_tree(
    zip: &mut zip::ZipWriter<fs::File>,
    root: &Path,
    dir: &Path,
    folder: &str,
) -> crate::Result<()> {
    for entry in chromium_core::session_io::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            return Err(format!("Cannot back up symbolic link: {}", path.display()).into());
        }
        if chromium_core::path_status::is_dir(&(kind)) {
            write_tree(zip, root, &path, folder)?;
        } else if chromium_core::path_status::is_file(&(kind)) && entry.file_name() != "session.lock" {
            let relative = path.strip_prefix(root)?;
            let name = format!("{folder}/{}", relative.to_string_lossy().replace('\\', "/"));
            zip.start_file(
                name,
                zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated),
            )?;
            io::copy(&mut chromium_core::session_io::File::open(path)?, zip)?;
        }
    }
    Ok(())
}
