//! Dateien des Spielers sicher schreiben (Gebiete, Dienstplan, Replays).

use std::io::Write as _;
use std::path::Path;

/// Schreibt `text` nach `path` und legt fehlende Ordner an. Erst entsteht
/// eine Datei `….tmp` daneben, dann ersetzt sie die alte: Bricht das
/// Schreiben ab, bleibt der bisherige Inhalt erhalten.
pub fn write(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    // Einem Verweis folgen, statt ihn zu ersetzen.
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let mut tmp = path.clone().into_os_string();
    tmp.push(".tmp");
    let result = std::fs::File::create(&tmp)
        .and_then(|mut f| f.write_all(text.as_bytes()).and_then(|()| f.sync_all()))
        .and_then(|()| std::fs::rename(&tmp, &path));
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Neuer Ordner, Ersetzen ohne Rest; scheitert es, bleibt alles, wie es war.
    #[test]
    fn replaces_whole_files_and_cleans_up() {
        let dir = std::env::temp_dir().join(format!("f29-file-{}", std::process::id()));
        let path = dir.join("neu/a.ron");
        write(&path, "erster, langer Inhalt").unwrap();
        write(&path, "zweiter").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "zweiter");
        assert!(write(&dir.join("neu"), "auf einen Ordner").is_err());
        let count = |d: &Path| std::fs::read_dir(d).unwrap().count();
        assert_eq!((count(&dir), count(&dir.join("neu"))), (1, 1), "keine .tmp übrig");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
