//! Parseo puro de la salida de git (`-z`), sin ejecutar procesos.
use chrono::{DateTime, Utc};
use orchestator_core::domain::{Commit, FileChange, PendingSnapshot};
use orchestator_core::{CoreError, CoreResult};

const RECORD: char = '\x1e';
const FIELD: char = '\x1f';

/// `añadidas\tquitadas\truta\0`, o en un renombre `añadidas\tquitadas\t\0vieja\0nueva\0`
/// (se queda con la nueva). Binarios (`-`) cuentan 0 líneas.
pub(crate) fn parse_numstat(raw: &[u8]) -> Vec<FileChange> {
    let text = String::from_utf8_lossy(raw);
    let mut tokens = text.split('\0');
    let mut out = Vec::new();
    while let Some(token) = tokens.next() {
        let token = token.trim_start_matches('\n');
        if token.is_empty() {
            continue;
        }
        let mut parts = token.splitn(3, '\t');
        let (Some(a), Some(r), Some(path)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let path = if path.is_empty() {
            let _old = tokens.next();
            match tokens.next() {
                Some(new) => new.to_string(),
                None => continue,
            }
        } else {
            path.to_string()
        };
        out.push(FileChange {
            path,
            added: a.parse().unwrap_or(0),
            removed: r.parse().unwrap_or(0),
        });
    }
    out
}

pub(crate) fn pending_snapshot(raw: &[u8]) -> PendingSnapshot {
    parse_numstat(raw)
        .into_iter()
        .map(|f| (f.path, (f.added, f.removed)))
        .collect()
}

/// Salida de `git log -z --numstat --format=%x1e%H%x1f%an%x1f%ae%x1f%aI`.
pub(crate) fn parse_log(raw: &[u8]) -> CoreResult<Vec<Commit>> {
    let text = String::from_utf8_lossy(raw);
    let mut out = Vec::new();
    for record in text.split(RECORD).filter(|r| !r.trim().is_empty()) {
        let (header, files) = record.split_once('\0').unwrap_or((record, ""));
        let fields: Vec<&str> = header.split(FIELD).collect();
        let [hash, name, email, date] = fields.as_slice() else {
            return Err(CoreError::Vcs(format!(
                "cabecera de commit inesperada: {header:?}"
            )));
        };
        let ts = DateTime::parse_from_rfc3339(date.trim())
            .map_err(|e| CoreError::Vcs(format!("fecha inválida '{date}': {e}")))?
            .with_timezone(&Utc);
        out.push(Commit {
            hash: hash.trim().to_string(),
            author_name: name.to_string(),
            author_email: email.to_string(),
            ts,
            files: parse_numstat(files.as_bytes()),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};

    #[test]
    fn numstat_handles_plain_binary_rename_and_odd_paths() {
        // Literal de texto (no `b"..."`): los byte strings no admiten "ñ".
        let raw = "3\t1\tsrc/a.rs\0-\t-\tlogo.png\0\
1\t0\t\0viejo.txt\0nuevo.txt\0\
2\t2\tcarpeta con espacios/ñandú.md\0";
        let files = parse_numstat(raw.as_bytes());
        let got: Vec<(&str, u64, u64)> = files
            .iter()
            .map(|f| (f.path.as_str(), f.added, f.removed))
            .collect();
        assert_eq!(
            got,
            vec![
                ("src/a.rs", 3, 1),
                ("logo.png", 0, 0),
                ("nuevo.txt", 1, 0),
                ("carpeta con espacios/ñandú.md", 2, 2),
            ]
        );
    }

    #[test]
    fn log_parses_headers_files_and_commits_without_files() {
        // Formato real de `git log -z --numstat --format=%x1e%H%x1f%an%x1f%ae%x1f%aI`
        // (comprobado con git 2.47): cabecera, `\0\n`, numstat con `-z`.
        let raw = "\x1eaaa\x1fAna\x1fana@x\x1f2026-11-09T18:23:09-04:00\0\n1\t0\t\0a.txt\0b.txt\0\
\x1ebbb\x1fBo\x1fbo@x\x1f2026-01-01T10:00:00Z\0\n4\t0\ta.txt\0\
\x1eccc\x1fCy\x1fcy@x\x1f2026-01-02T10:00:00Z\0";
        let commits = parse_log(raw.as_bytes()).unwrap();
        assert_eq!(commits.len(), 3);
        assert_eq!(commits[0].hash, "aaa");
        assert_eq!(commits[0].author_name, "Ana");
        assert_eq!(commits[0].author_email, "ana@x");
        assert_eq!(
            commits[0].ts,
            Utc.with_ymd_and_hms(2026, 11, 9, 22, 23, 9).unwrap()
        );
        assert_eq!(commits[0].files[0].path, "b.txt");
        assert_eq!(commits[1].files[0].added, 4);
        assert!(commits[2].files.is_empty());
    }

    #[test]
    fn log_rejects_a_bad_date() {
        let raw = "\x1eaaa\x1fAna\x1fana@x\x1fayer\0";
        assert!(parse_log(raw.as_bytes()).is_err());
    }

    #[test]
    fn pending_snapshot_keys_by_path() {
        let snap = pending_snapshot(b"5\t0\tb.txt\0-\t-\timg.png\0");
        assert_eq!(snap.get("b.txt"), Some(&(5, 0)));
        assert_eq!(snap.get("img.png"), Some(&(0, 0)));
    }
}
