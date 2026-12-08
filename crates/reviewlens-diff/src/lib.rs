//! Parser determinista de diffs unificados en formato `git diff`.
//!
//! Reglas:
//! - Trabaja sobre bytes y no normaliza rutas ni finales de linea: un `\r` final se
//!   conserva en el contenido.
//! - El cuerpo de cada hunk se consume segun los conteos de su encabezado `@@`, de modo
//!   que una linea de contenido que empiece con `--- ` o `diff --git` no se confunde
//!   con un encabezado.
//! - Los IDs de linea son deterministas dentro del diff: `f{archivo}h{hunk}l{linea}`.
//! - Nunca se descarta un archivo: binarios y cambios sin hunks aparecen con su metadata.

use reviewlens_core::{DiffLine, FileChange, FileStatus, Hunk, LineKind};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("linea {line}: {message}")]
pub struct ParseError {
    /// Linea del diff (base 1) donde se detecto el problema.
    pub line: usize,
    pub message: String,
}

/// SHA-256 hexadecimal de los bytes del diff tal como se recibieron.
pub fn diff_hash(input: &[u8]) -> String {
    hex::encode(Sha256::digest(input))
}

/// Parsea un diff unificado de Git y devuelve los archivos en el orden del diff.
pub fn parse(input: &[u8]) -> Result<Vec<FileChange>, ParseError> {
    let mut lines: Vec<&[u8]> = input.split(|b| *b == b'\n').collect();
    if lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }

    let mut files = Vec::new();
    let mut current: Option<FileBuilder> = None;
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i];

        if let Some(rest) = line.strip_prefix(b"diff --git ") {
            if let Some(builder) = current.take() {
                files.push(builder.finish(files.len()));
            }
            current = Some(FileBuilder::from_header(rest));
            i += 1;
            continue;
        }

        let Some(builder) = current.as_mut() else {
            // Texto previo al primer archivo (por ejemplo, encabezados de correo): se ignora.
            i += 1;
            continue;
        };

        if line.starts_with(b"@@ ") {
            let hunk = parse_hunk(&lines, &mut i)?;
            builder.hunks.push(hunk);
            continue;
        }

        if line.starts_with(b"GIT binary patch") {
            builder.binary = true;
            i += 1;
            while i < lines.len() && !lines[i].starts_with(b"diff --git ") {
                i += 1;
            }
            continue;
        }

        builder.apply_extended_header(line);
        i += 1;
    }

    if let Some(builder) = current.take() {
        files.push(builder.finish(files.len()));
    }

    Ok(files)
}

#[derive(Default)]
struct FileBuilder {
    header_old: Option<String>,
    header_new: Option<String>,
    minus_path: Option<Option<String>>,
    plus_path: Option<Option<String>>,
    rename_from: Option<String>,
    rename_to: Option<String>,
    copy_from: Option<String>,
    copy_to: Option<String>,
    new_file: bool,
    deleted_file: bool,
    old_mode: Option<String>,
    new_mode: Option<String>,
    binary: bool,
    hunks: Vec<Hunk>,
}

impl FileBuilder {
    fn from_header(rest: &[u8]) -> Self {
        let (old, new) = split_git_header(rest);
        Self {
            header_old: old,
            header_new: new,
            ..Self::default()
        }
    }

    fn apply_extended_header(&mut self, line: &[u8]) {
        if let Some(v) = line.strip_prefix(b"--- ") {
            self.minus_path = Some(parse_marker_path(v, "a/"));
        } else if let Some(v) = line.strip_prefix(b"+++ ") {
            self.plus_path = Some(parse_marker_path(v, "b/"));
        } else if let Some(v) = line.strip_prefix(b"rename from ") {
            self.rename_from = Some(unquote(v));
        } else if let Some(v) = line.strip_prefix(b"rename to ") {
            self.rename_to = Some(unquote(v));
        } else if let Some(v) = line.strip_prefix(b"copy from ") {
            self.copy_from = Some(unquote(v));
        } else if let Some(v) = line.strip_prefix(b"copy to ") {
            self.copy_to = Some(unquote(v));
        } else if let Some(v) = line.strip_prefix(b"new file mode ") {
            self.new_file = true;
            self.new_mode = Some(lossy(v));
        } else if let Some(v) = line.strip_prefix(b"deleted file mode ") {
            self.deleted_file = true;
            self.old_mode = Some(lossy(v));
        } else if let Some(v) = line.strip_prefix(b"old mode ") {
            self.old_mode = Some(lossy(v));
        } else if let Some(v) = line.strip_prefix(b"new mode ") {
            self.new_mode = Some(lossy(v));
        } else if line.starts_with(b"Binary files ") && line.ends_with(b" differ") {
            self.binary = true;
        }
        // `index`, `similarity index` y similares no aportan al modelo.
    }

    fn finish(self, file_index: usize) -> FileChange {
        let status = if self.new_file {
            FileStatus::Added
        } else if self.deleted_file {
            FileStatus::Deleted
        } else if self.rename_from.is_some() || self.rename_to.is_some() {
            FileStatus::Renamed
        } else if self.copy_from.is_some() || self.copy_to.is_some() {
            FileStatus::Copied
        } else {
            FileStatus::Modified
        };

        let old_path = match status {
            FileStatus::Added => None,
            _ => self
                .rename_from
                .or(self.copy_from)
                .or(self.minus_path.flatten())
                .or(self.header_old),
        };
        let new_path = match status {
            FileStatus::Deleted => None,
            _ => self
                .rename_to
                .or(self.copy_to)
                .or(self.plus_path.flatten())
                .or(self.header_new),
        };

        let mode_change = match (&self.old_mode, &self.new_mode) {
            (Some(o), Some(n)) if o != n && !self.new_file && !self.deleted_file => {
                Some(format!("{o} -> {n}"))
            }
            _ => None,
        };

        let mut hunks = self.hunks;
        let mut additions = 0;
        let mut deletions = 0;
        for (hi, hunk) in hunks.iter_mut().enumerate() {
            for (li, line) in hunk.lines.iter_mut().enumerate() {
                line.id = format!("f{file_index}h{hi}l{li}");
                match line.kind {
                    LineKind::Add => additions += 1,
                    LineKind::Delete => deletions += 1,
                    LineKind::Context => {}
                }
            }
        }

        FileChange {
            old_path,
            new_path,
            status,
            binary: self.binary,
            mode_change,
            additions,
            deletions,
            hunks,
        }
    }
}

/// Consume un hunk completo desde `lines[*i]` (el encabezado `@@`) y deja `*i` en la
/// primera linea posterior al hunk.
fn parse_hunk(lines: &[&[u8]], i: &mut usize) -> Result<Hunk, ParseError> {
    let (old_start, old_lines, new_start, new_lines, section) = parse_hunk_header(lines[*i])
        .ok_or_else(|| ParseError {
            line: *i + 1,
            message: "encabezado de hunk invalido".into(),
        })?;
    *i += 1;

    let mut remaining_old = old_lines;
    let mut remaining_new = new_lines;
    let mut old_no = old_start;
    let mut new_no = new_start;
    let mut out: Vec<DiffLine> = Vec::new();

    while remaining_old > 0 || remaining_new > 0 {
        let Some(&line) = lines.get(*i) else {
            return Err(ParseError {
                line: *i + 1,
                message: format!(
                    "hunk truncado: faltan {remaining_old} lineas antiguas y {remaining_new} nuevas"
                ),
            });
        };
        let (kind, content) = match line.first() {
            Some(b' ') => (LineKind::Context, &line[1..]),
            // Algunas herramientas eliminan el espacio de una linea de contexto vacia.
            None => (LineKind::Context, line),
            Some(b'+') => (LineKind::Add, &line[1..]),
            Some(b'-') => (LineKind::Delete, &line[1..]),
            Some(b'\\') => {
                mark_no_newline(&mut out);
                *i += 1;
                continue;
            }
            _ => {
                return Err(ParseError {
                    line: *i + 1,
                    message: "linea de hunk sin prefijo valido".into(),
                });
            }
        };

        let (old_line, new_line) = match kind {
            LineKind::Context => {
                if remaining_old == 0 || remaining_new == 0 {
                    return Err(overflow(*i));
                }
                remaining_old -= 1;
                remaining_new -= 1;
                old_no += 1;
                new_no += 1;
                (Some(old_no - 1), Some(new_no - 1))
            }
            LineKind::Delete => {
                if remaining_old == 0 {
                    return Err(overflow(*i));
                }
                remaining_old -= 1;
                old_no += 1;
                (Some(old_no - 1), None)
            }
            LineKind::Add => {
                if remaining_new == 0 {
                    return Err(overflow(*i));
                }
                remaining_new -= 1;
                new_no += 1;
                (None, Some(new_no - 1))
            }
        };

        out.push(DiffLine {
            id: String::new(),
            kind,
            old_line,
            new_line,
            content: lossy(content),
            no_newline_at_eof: false,
        });
        *i += 1;
    }

    // Marcador `\ No newline at end of file` tras la ultima linea del hunk.
    if lines.get(*i).is_some_and(|l| l.first() == Some(&b'\\')) {
        mark_no_newline(&mut out);
        *i += 1;
    }

    Ok(Hunk {
        old_start,
        old_lines,
        new_start,
        new_lines,
        section,
        lines: out,
    })
}

fn overflow(i: usize) -> ParseError {
    ParseError {
        line: i + 1,
        message: "el hunk tiene mas lineas que las declaradas".into(),
    }
}

fn mark_no_newline(out: &mut [DiffLine]) {
    if let Some(last) = out.last_mut() {
        last.no_newline_at_eof = true;
    }
}

/// `@@ -a[,b] +c[,d] @@[ seccion]`
fn parse_hunk_header(line: &[u8]) -> Option<(u32, u32, u32, u32, String)> {
    let text = String::from_utf8_lossy(line.get(3..)?);
    let (ranges, section) = text.split_once(" @@")?;
    let (old, new) = ranges.split_once(' ')?;
    let (old_start, old_lines) = parse_range(old.strip_prefix('-')?)?;
    let (new_start, new_lines) = parse_range(new.strip_prefix('+')?)?;
    let section = section.strip_prefix(' ').unwrap_or(section).to_string();
    Some((old_start, old_lines, new_start, new_lines, section))
}

fn parse_range(s: &str) -> Option<(u32, u32)> {
    match s.split_once(',') {
        Some((start, len)) => Some((start.parse().ok()?, len.parse().ok()?)),
        None => Some((s.parse().ok()?, 1)),
    }
}

/// Ruta de una linea `---`/`+++`. `/dev/null` devuelve `None`.
fn parse_marker_path(raw: &[u8], prefix: &str) -> Option<String> {
    let path = if raw.first() == Some(&b'"') {
        unquote(raw)
    } else {
        // Sin comillas, un tab separa la ruta de metadatos opcionales.
        let end = raw.iter().position(|b| *b == b'\t').unwrap_or(raw.len());
        lossy(&raw[..end])
    };
    if path == "/dev/null" {
        return None;
    }
    Some(strip_prefix(path, prefix))
}

/// Separa `a/X b/Y` del encabezado `diff --git`. Para rutas sin comillas y sin
/// renombre, ambas mitades son iguales; en otro caso se usa la primera ocurrencia de
/// ` b/`. Solo se usa como respaldo cuando no hay lineas `---`/`+++` ni `rename`.
fn split_git_header(rest: &[u8]) -> (Option<String>, Option<String>) {
    if rest.first() == Some(&b'"') {
        let (first, tail) = take_quoted(rest);
        let tail = tail.strip_prefix(b" ").unwrap_or(tail);
        return (
            Some(strip_prefix(first, "a/")),
            Some(strip_prefix(read_token(tail), "b/")),
        );
    }

    if rest.len() % 2 == 1 {
        let half = rest.len() / 2;
        let (left, right) = (&rest[..half], &rest[half + 1..]);
        if rest[half] == b' ' && left.get(2..) == right.get(2..) {
            return (
                Some(strip_prefix(lossy(left), "a/")),
                Some(strip_prefix(lossy(right), "b/")),
            );
        }
    }

    match rest.windows(3).position(|w| w == b" b/") {
        Some(pos) => (
            Some(strip_prefix(lossy(&rest[..pos]), "a/")),
            Some(strip_prefix(read_token(&rest[pos + 1..]), "b/")),
        ),
        None => (None, None),
    }
}

fn read_token(raw: &[u8]) -> String {
    if raw.first() == Some(&b'"') {
        take_quoted(raw).0
    } else {
        lossy(raw)
    }
}

fn strip_prefix(path: String, prefix: &str) -> String {
    match path.strip_prefix(prefix) {
        Some(stripped) => stripped.to_string(),
        None => path,
    }
}

/// Lee un token entre comillas al inicio de `raw` y devuelve (valor, resto).
fn take_quoted(raw: &[u8]) -> (String, &[u8]) {
    let mut end = 1;
    while end < raw.len() {
        match raw[end] {
            b'\\' => end += 2,
            b'"' => break,
            _ => end += 1,
        }
    }
    let end = end.min(raw.len() - 1);
    (unquote(&raw[..=end]), &raw[end + 1..])
}

/// Deshace el escapado estilo C que usa Git para rutas con caracteres especiales.
fn unquote(raw: &[u8]) -> String {
    let Some(inner) = raw.strip_prefix(b"\"").and_then(|r| r.strip_suffix(b"\"")) else {
        return lossy(raw);
    };
    let mut out = Vec::with_capacity(inner.len());
    let mut i = 0;
    while i < inner.len() {
        if inner[i] != b'\\' || i + 1 >= inner.len() {
            out.push(inner[i]);
            i += 1;
            continue;
        }
        let escaped = inner[i + 1];
        if escaped.is_ascii_digit() && i + 4 <= inner.len() {
            let octal = std::str::from_utf8(&inner[i + 1..i + 4]).ok();
            if let Some(byte) = octal.and_then(|o| u8::from_str_radix(o, 8).ok()) {
                out.push(byte);
                i += 4;
                continue;
            }
        }
        out.push(match escaped {
            b'n' => b'\n',
            b't' => b'\t',
            b'r' => b'\r',
            b'a' => 0x07,
            b'b' => 0x08,
            b'f' => 0x0c,
            b'v' => 0x0b,
            other => other,
        });
        i += 2;
    }
    lossy(&out)
}

fn lossy(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}
