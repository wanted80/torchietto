use super::support::*;
use std::fs;

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    bytes.extend(width.to_be_bytes());
    bytes.extend(height.to_be_bytes());
    bytes
}

fn webp(format: &[u8; 4], header: &[u8]) -> Vec<u8> {
    let mut bytes = b"RIFF\0\0\0\0WEBP".to_vec();
    bytes.extend(format);
    bytes.extend((header.len() as u32).to_le_bytes());
    bytes.extend(header);
    bytes
}

#[test]
fn cover_headers_supply_the_published_intrinsic_dimensions() {
    let site = Site::journal();
    let dir = site.root().join(ARTICLE);
    fs::remove_file(dir.join("cover.webp")).expect("remove original cover");
    for (name, data, width, height, mime) in [
        ("cover.png", png(400, 300), 400, 300, "png"),
        (
            "cover.jpg",
            vec![
                255, 216, 255, 255, 224, 0, 4, 0, 0, 255, 194, 0, 11, 8, 1, 44, 1, 144, 1, 1, 17, 0,
            ],
            400,
            300,
            "jpeg",
        ),
        (
            "cover.webp",
            webp(b"VP8X", &[0, 0, 0, 0, 143, 1, 0, 43, 1, 0]),
            400,
            300,
            "webp",
        ),
        (
            "cover.webp",
            webp(b"VP8L", &[0x2f, 1, 0x80, 0, 0]),
            2,
            3,
            "webp",
        ),
        (
            "cover.webp",
            webp(b"VP8 ", &[0, 0, 0, 0x9d, 1, 0x2a, 2, 0, 3, 0]),
            2,
            3,
            "webp",
        ),
    ] {
        site.write(&format!("{ARTICLE}/{name}"), data);
        site.cli(&["build"]);
        let html = site.read("public/articles/tide-tables/index.html");
        for (key, value) in [
            ("width", width.to_string()),
            ("height", height.to_string()),
            ("type", format!("image/{mime}")),
        ] {
            assert!(html.contains(&format!("property=\"og:image:{key}\" content=\"{value}\"")));
        }
        fs::remove_file(dir.join(name)).expect("remove test cover");
    }
}

#[test]
fn rejects_truncated_mismatched_and_oversized_cover_headers() {
    let site = Site::journal();
    let dir = site.root().join(ARTICLE);
    fs::remove_file(dir.join("cover.webp")).expect("remove original cover");
    for (name, bytes) in [
        ("cover.png", png(0, 1)),
        ("cover.png", png(1, 32769)),
        ("cover.png", b"incomplete".to_vec()),
        ("cover.webp", webp(b"VP8L", &[0; 6])),
        ("cover.jpg", vec![255, 216, 0, 0]),
        ("cover.jpg", vec![255, 216, 255, 217]),
        ("cover.jpg", vec![255, 216, 255, 225, 0, 1]),
        ("cover.jpg", vec![255, 216, 255, 194, 0, 11, 8]),
    ] {
        site.write(&format!("{ARTICLE}/{name}"), bytes);
        assert!(site.error(&["validate"]).contains(name));
        fs::remove_file(dir.join(name)).expect("remove test cover");
    }
}
