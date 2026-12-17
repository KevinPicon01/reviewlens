//! Imagenes de la descripcion de un PR. En repos privados, las imagenes subidas a GitHub solo
//! se ven con sesion: el HTML que entrega la API trae, para cada una, un enlace firmado y
//! temporal. Aqui se empareja cada imagen con ese enlace, se limitan los dominios a los de
//! GitHub y se arma la data URL que muestra la interfaz.

use url::Url;

/// Tamano maximo de una imagen descargada.
pub const MAX_IMAGE_BYTES: usize = 10 * 1024 * 1024;

/// Id de la imagen subida (UUID), igual en la URL original y en la firmada.
pub fn asset_key(url: &str) -> Option<String> {
    let bytes = url.as_bytes();
    (0..bytes.len().saturating_sub(35))
        .filter(|&i| url.is_char_boundary(i) && url.is_char_boundary(i + 36))
        .map(|i| &url[i..i + 36])
        .find(|candidate| is_uuid(candidate))
        .map(str::to_string)
}

fn is_uuid(s: &str) -> bool {
    s.len() == 36
        && s.char_indices().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// Fuentes de las etiquetas `<img>` del HTML, en orden y con `&amp;` resuelto.
pub fn html_image_sources(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(start) = rest.find("<img") {
        let tag_end = rest[start..].find('>').map_or(rest.len(), |e| start + e);
        let tag = &rest[start..tag_end];
        if let Some(src) = attribute(tag, "src") {
            out.push(src.replace("&amp;", "&"));
        }
        rest = &rest[tag_end..];
    }
    out
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut search = tag;
    while let Some(pos) = search.find(name) {
        let preceded = search[..pos]
            .chars()
            .last()
            .is_none_or(|c| c.is_whitespace());
        let after = search[pos + name.len()..].trim_start();
        if preceded && let Some(value) = after.strip_prefix('=') {
            let value = value.trim_start();
            let quote = value.chars().next()?;
            if quote == '"' || quote == '\'' {
                let inner = &value[1..];
                return inner.find(quote).map(|end| &inner[..end]);
            }
        }
        search = &search[pos + name.len()..];
    }
    None
}

/// URL a descargar para una imagen de la descripcion: su enlace firmado si GitHub lo entrego,
/// o la propia URL si es de un dominio de imagenes de GitHub. `None` si no se debe descargar.
pub fn signed_url_for(original: &str, signed: &[String]) -> Option<String> {
    if let Some(key) = asset_key(original)
        && let Some(found) = signed
            .iter()
            .find(|s| asset_key(s).as_deref() == Some(key.as_str()))
        && is_allowed_image_url(found)
    {
        return Some(found.clone());
    }
    is_allowed_image_url(original).then(|| original.to_string())
}

/// Solo https y dominios de imagenes de GitHub: la descripcion es contenido no confiable y no
/// debe hacer que la app pida URLs arbitrarias.
pub fn is_allowed_image_url(raw: &str) -> bool {
    let Ok(url) = Url::parse(raw) else {
        return false;
    };
    if url.scheme() != "https" {
        return false;
    }
    match url.host_str() {
        Some(
            "private-user-images.githubusercontent.com"
            | "user-images.githubusercontent.com"
            | "raw.githubusercontent.com"
            | "camo.githubusercontent.com",
        ) => true,
        Some("github.com") => url.path().starts_with("/user-attachments/assets/"),
        _ => false,
    }
}

/// Tipo de imagen segun sus primeros bytes. SVG y cualquier otra cosa (por ejemplo, una
/// pagina de login) se rechazan.
pub fn sniff_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

pub fn data_url(mime: &str, bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4 + mime.len() + 13);
    out.push_str("data:");
    out.push_str(mime);
    out.push_str(";base64,");
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// Descarga una imagen ya validada con `is_allowed_image_url` (solo https, sin seguir
/// redirecciones a otros protocolos, con tope de tamano y tiempo) y devuelve su data URL.
pub async fn fetch_data_url(url: &str) -> Result<String, reviewlens_core::AppError> {
    use reviewlens_core::{AppError, ErrorCode};
    use reviewlens_process::exec::{Limits, run};
    if !is_allowed_image_url(url) {
        return Err(AppError::new(
            ErrorCode::InvalidInput,
            "La imagen no es de un dominio de GitHub.",
        ));
    }
    let curl = reviewlens_process::tools::resolve("curl").ok_or_else(|| {
        AppError::new(
            ErrorCode::ToolNotFound,
            "No se encontro curl para descargar la imagen.",
        )
    })?;
    let max = MAX_IMAGE_BYTES.to_string();
    let out = run(
        &curl,
        &[
            "-sS",
            "--fail",
            "-L",
            "--max-redirs",
            "3",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-time",
            "30",
            "--max-filesize",
            &max,
            url,
        ],
        Limits {
            timeout: std::time::Duration::from_secs(40),
            max_stdout: MAX_IMAGE_BYTES + 1,
            max_stderr: 16 * 1024,
        },
    )
    .await?;
    if !out.success {
        return Err(AppError::new(
            ErrorCode::ExternalCommandFailed,
            "GitHub no entrego la imagen (el enlace pudo vencer). Recarga el resumen.",
        ));
    }
    let mime = sniff_mime(&out.stdout).ok_or_else(|| {
        AppError::new(
            ErrorCode::ParseError,
            "Lo descargado no es una imagen PNG, JPEG, GIF o WebP.",
        )
    })?;
    Ok(data_url(mime, &out.stdout))
}
