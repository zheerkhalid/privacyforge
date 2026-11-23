//! Build script: renders the PrivacyForge icon (vector, via tiny-skia) into a
//! multi-size .ico and a PNG for the window, then embeds the icon, manifest and version info.

#![allow(clippy::field_reassign_with_default)]

use std::{env, fs, path::PathBuf};
use tiny_skia::*;

fn rounded_rect(x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> Path {
    let mut pb = PathBuilder::new();
    pb.move_to(x0 + r, y0);
    pb.line_to(x1 - r, y0);
    pb.quad_to(x1, y0, x1, y0 + r);
    pb.line_to(x1, y1 - r);
    pb.quad_to(x1, y1, x1 - r, y1);
    pb.line_to(x0 + r, y1);
    pb.quad_to(x0, y1, x0, y1 - r);
    pb.line_to(x0, y0 + r);
    pb.quad_to(x0, y0, x0 + r, y0);
    pb.close();
    pb.finish().expect("rounded rect")
}

fn render_icon(size: u32) -> Vec<u8> {
    let mut pm = Pixmap::new(size, size).expect("pixmap");
    let s = size as f32 / 256.0;
    let id = Transform::identity();

    // Background: rounded square, deep sea teal -> warm gold.
    let (x0, y0, x1, y1) = (8.0 * s, 8.0 * s, 248.0 * s, 248.0 * s);
    let bg = rounded_rect(x0, y0, x1, y1, 56.0 * s);
    let mut paint = Paint::default();
    paint.anti_alias = true;
    paint.shader = LinearGradient::new(
        Point::from_xy(x0, y0),
        Point::from_xy(x1, y1),
        vec![
            GradientStop::new(0.0, Color::from_rgba8(0x0b, 0x7a, 0x78, 255)),
            GradientStop::new(0.5, Color::from_rgba8(0x5f, 0x9e, 0x62, 255)),
            GradientStop::new(1.0, Color::from_rgba8(0xf2, 0xb5, 0x3a, 255)),
        ],
        SpreadMode::Pad,
        id,
    )
    .expect("gradient");
    pm.fill_path(&bg, &paint, FillRule::Winding, id, None);

    let mut white = Paint::default();
    white.anti_alias = true;
    white.set_color_rgba8(255, 255, 255, 255);
    let mut cut = Paint::default();
    cut.anti_alias = true;
    cut.set_color_rgba8(0, 0, 0, 0);
    cut.blend_mode = BlendMode::Clear;
    let round = |width: f32| Stroke {
        width: width * s,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };

    // A white shield.
    let mut pb = PathBuilder::new();
    pb.move_to(128.0 * s, 36.0 * s);
    pb.cubic_to(
        160.0 * s,
        52.0 * s,
        182.0 * s,
        58.0 * s,
        206.0 * s,
        58.0 * s,
    );
    pb.cubic_to(
        208.0 * s,
        140.0 * s,
        182.0 * s,
        192.0 * s,
        128.0 * s,
        222.0 * s,
    );
    pb.cubic_to(74.0 * s, 192.0 * s, 48.0 * s, 140.0 * s, 50.0 * s, 58.0 * s);
    pb.cubic_to(74.0 * s, 58.0 * s, 96.0 * s, 52.0 * s, 128.0 * s, 36.0 * s);
    pb.close();
    let shield = pb.finish().expect("shield");
    let mut layer = Pixmap::new(size, size).expect("layer");
    layer.fill_path(&shield, &white, FillRule::Winding, id, None);

    // The eye, cut out of the shield: an almond outline with a pupil, crossed out.
    let (cx, cy) = (128.0, 126.0);
    let small = size < 32;
    let mut pb = PathBuilder::new();
    pb.move_to((cx - 52.0) * s, cy * s);
    pb.quad_to(cx * s, (cy - 46.0) * s, (cx + 52.0) * s, cy * s);
    pb.quad_to(cx * s, (cy + 46.0) * s, (cx - 52.0) * s, cy * s);
    pb.close();
    let eye = pb.finish().expect("eye");
    layer.stroke_path(
        &eye,
        &cut,
        &round(if small { 16.0 } else { 11.0 }),
        id,
        None,
    );
    let mut pb = PathBuilder::new();
    pb.push_circle(cx * s, cy * s, if small { 13.0 } else { 15.0 } * s);
    let pupil = pb.finish().expect("pupil");
    layer.fill_path(&pupil, &cut, FillRule::Winding, id, None);
    // The slash: a wide cut so it reads at small sizes, then the line itself.
    let mut pb = PathBuilder::new();
    pb.move_to((cx - 50.0) * s, (cy + 46.0) * s);
    pb.line_to((cx + 50.0) * s, (cy - 46.0) * s);
    let slash = pb.finish().expect("slash");
    layer.stroke_path(
        &slash,
        &cut,
        &round(if small { 30.0 } else { 26.0 }),
        id,
        None,
    );
    let mut pb = PathBuilder::new();
    pb.move_to((cx - 42.0) * s, (cy + 38.0) * s);
    pb.line_to((cx + 42.0) * s, (cy - 38.0) * s);
    let slash_line = pb.finish().expect("slash line");
    // Clip the visible slash to the shield.
    let mut mask = Mask::new(size, size).expect("mask");
    mask.fill_path(&shield, FillRule::Winding, true, id);
    layer.stroke_path(
        &slash_line,
        &white,
        &round(if small { 12.0 } else { 9.0 }),
        id,
        Some(&mask),
    );

    pm.draw_pixmap(0, 0, layer.as_ref(), &PixmapPaint::default(), id, None);
    pm.encode_png().expect("png")
}

fn write_ico(path: &PathBuf, sizes: &[u32]) {
    let pngs: Vec<Vec<u8>> = sizes.iter().map(|&s| render_icon(s)).collect();
    let mut out = Vec::new();
    out.extend_from_slice(&[0, 0, 1, 0]);
    out.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (i, &s) in sizes.iter().enumerate() {
        let b = if s >= 256 { 0 } else { s as u8 };
        out.extend_from_slice(&[b, b, 0, 0, 1, 0, 32, 0]);
        out.extend_from_slice(&(pngs[i].len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += pngs[i].len() as u32;
    }
    for p in &pngs {
        out.extend_from_slice(p);
    }
    fs::write(path, out).expect("write ico");
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let ico = out.join("privacyforge.ico");
    write_ico(&ico, &[16, 20, 24, 32, 40, 48, 64, 256]);
    let png = render_icon(256);
    fs::write(out.join("icon-256.png"), &png).expect("write png");
    let docs_png = PathBuf::from("docs/assets/privacyforge-icon.png");
    if fs::read(&docs_png).ok().as_deref() != Some(&png[..]) {
        let _ = fs::create_dir_all("docs/assets");
        let _ = fs::write(&docs_png, &png);
    }

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let ver = env::var("CARGO_PKG_VERSION").expect("version");
    let parts: Vec<u16> = ver
        .split(['.', '-'])
        .take(3)
        .map(|p| p.parse().unwrap_or(0))
        .collect();
    let (ma, mi, pa) = (
        parts[0],
        parts.get(1).copied().unwrap_or(0),
        parts.get(2).copied().unwrap_or(0),
    );
    let ver4 = format!("{ma}.{mi}.{pa}.0");
    println!("cargo:rerun-if-changed=res/privacyforge.manifest.in");
    let manifest = fs::read_to_string("res/privacyforge.manifest.in")
        .expect("manifest")
        .replace("@VERSION4@", &ver4);
    let manifest_path = out.join("privacyforge.manifest");
    fs::write(&manifest_path, manifest).expect("write manifest");
    let esc = |p: &PathBuf| p.display().to_string().replace('\\', "\\\\");
    let rc = format!(
        r#"#pragma code_page(65001)
1 ICON "{ico}"
1 24 "{manifest}"
1 VERSIONINFO
FILEVERSION {ma},{mi},{pa},0
PRODUCTVERSION {ma},{mi},{pa},0
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "Zheer Khalid (zheer.dev)"
      VALUE "FileDescription", "PrivacyForge privacy settings"
      VALUE "FileVersion", "{ver}"
      VALUE "InternalName", "PrivacyForge"
      VALUE "LegalCopyright", "Copyright (c) 2026 Zheer Khalid. MIT License."
      VALUE "OriginalFilename", "PrivacyForge.exe"
      VALUE "ProductName", "PrivacyForge"
      VALUE "ProductVersion", "{ver}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        ico = esc(&ico),
        manifest = esc(&manifest_path),
    );
    let rc_path = out.join("privacyforge.rc");
    fs::write(&rc_path, rc).expect("write rc");
    embed_resource::compile(&rc_path, embed_resource::NONE);
    println!("cargo:rustc-link-arg-bins=/MANIFEST:NO");
}
