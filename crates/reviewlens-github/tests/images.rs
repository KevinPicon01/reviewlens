//! Imagenes de la descripcion del PR: emparejar con los enlaces firmados de GitHub,
//! limitar los dominios y entregar data URLs.

use reviewlens_github::images::{
    asset_key, data_url, html_image_sources, is_allowed_image_url, signed_url_for, sniff_mime,
};

const UUID: &str = "3f05d7e6-cdc5-435a-b873-96d95f4602e0";

#[test]
fn asset_key_matches_original_and_signed_urls() {
    let original = format!("https://github.com/user-attachments/assets/{UUID}");
    let signed = format!(
        "https://private-user-images.githubusercontent.com/127250553/746618361-{UUID}.png?jwt=abc.def"
    );
    assert_eq!(asset_key(&original).as_deref(), Some(UUID));
    assert_eq!(asset_key(&signed).as_deref(), Some(UUID));
    assert_eq!(asset_key("https://example.com/a.png"), None);
}

#[test]
fn html_sources_are_extracted_and_unescaped() {
    let html = format!(
        r#"<p><a href="x"><img width="1" alt="image" src="https://private-user-images.githubusercontent.com/1/2-{UUID}.png?jwt=a&amp;b=c" style="x"></a></p><img src='https://raw.githubusercontent.com/o/r/main/x.png'>"#
    );
    assert_eq!(
        html_image_sources(&html),
        vec![
            format!("https://private-user-images.githubusercontent.com/1/2-{UUID}.png?jwt=a&b=c"),
            "https://raw.githubusercontent.com/o/r/main/x.png".to_string(),
        ]
    );
}

#[test]
fn signed_url_is_found_by_asset_and_falls_back_to_allowed_original() {
    let signed = vec![format!(
        "https://private-user-images.githubusercontent.com/1/2-{UUID}.png?jwt=t"
    )];
    let original = format!("https://github.com/user-attachments/assets/{UUID}");
    assert_eq!(signed_url_for(&original, &signed), Some(signed[0].clone()));
    let raw = "https://raw.githubusercontent.com/o/r/main/x.png";
    assert_eq!(signed_url_for(raw, &signed).as_deref(), Some(raw));
    assert_eq!(signed_url_for("https://evil.example/x.png", &signed), None);
}

#[test]
fn only_github_image_hosts_over_https_are_allowed() {
    for ok in [
        "https://private-user-images.githubusercontent.com/1/x.png?jwt=a",
        "https://user-images.githubusercontent.com/1/x.png",
        "https://github.com/user-attachments/assets/abc",
        "https://raw.githubusercontent.com/o/r/main/x.png",
        "https://camo.githubusercontent.com/abc",
    ] {
        assert!(is_allowed_image_url(ok), "{ok}");
    }
    for bad in [
        "http://private-user-images.githubusercontent.com/1/x.png",
        "https://github.com/settings/profile",
        "https://example.com/x.png",
        "https://github.com.evil.example/user-attachments/assets/a",
        "file:///etc/passwd",
    ] {
        assert!(!is_allowed_image_url(bad), "{bad}");
    }
}

#[test]
fn mime_is_sniffed_from_bytes_and_svg_or_html_rejected() {
    assert_eq!(sniff_mime(b"\x89PNG\r\n\x1a\nrest"), Some("image/png"));
    assert_eq!(sniff_mime(b"\xff\xd8\xff\xe0rest"), Some("image/jpeg"));
    assert_eq!(sniff_mime(b"GIF89a..."), Some("image/gif"));
    assert_eq!(
        sniff_mime(b"RIFF\x00\x00\x00\x00WEBPVP8 "),
        Some("image/webp")
    );
    assert_eq!(sniff_mime(b"<svg xmlns='x'></svg>"), None);
    assert_eq!(sniff_mime(b"<html>login</html>"), None);
}

#[test]
fn data_url_is_base64() {
    assert_eq!(data_url("image/png", b"Man"), "data:image/png;base64,TWFu");
    assert_eq!(data_url("image/png", b"Ma"), "data:image/png;base64,TWE=");
    assert_eq!(data_url("image/png", b"M"), "data:image/png;base64,TQ==");
}

#[test]
fn asset_key_tolerates_non_ascii_urls() {
    assert_eq!(
        asset_key("https://example.com/cañón-ñandú-éxito-ü.png"),
        None
    );
    let url = format!("https://github.com/ñ/{UUID}");
    assert_eq!(asset_key(&url).as_deref(), Some(UUID));
}
