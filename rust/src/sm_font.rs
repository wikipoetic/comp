//! Etterna's bitmap fonts (Font.cpp): an .ini with the character widths and,
//! per `[page]`, a picture divided into frames. 'Til Death and Rebirth set
//! their text in these, so their looks read them from the themes folder.

use crate::config::read_text;
use macroquad::prelude::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Pages worth loading, in the order Etterna reads them: a later one's
/// characters win. The rest is kanji, which Windows' font draws.
const PAGES: [&str; 8] = ["alt", "ank", "compatible", "main", "numbers", "symbol", "symbol2", "symbol3"];

#[derive(Default, Debug, PartialEq)]
struct Page {
    baseline: f32,
    top: f32,
    advance: f32,
    default_width: Option<f32>,
    widths: HashMap<usize, f32>,
    /// character -> (row, column)
    chars: HashMap<char, (usize, usize)>,
}

/// One size step of a page's picture: full, half, quarter.
type Levels = Vec<Texture2D>;

#[derive(Clone, Copy)]
struct Glyph {
    page: usize,
    /// the frame's corner and the part of it that's drawn, in font units
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    advance: f32,
    top: f32,
    baseline: f32,
}

pub struct SmFont {
    pages: Vec<(Levels, f32)>,
    glyphs: HashMap<char, Glyph>,
    /// the size in the font's name (24 or 48)
    pub size: f32,
}

fn parse(text: &str) -> HashMap<String, Page> {
    let mut pages: HashMap<String, Page> = HashMap::new();
    let mut common = Page { baseline: -1.0, top: -1.0, ..Default::default() };
    let mut name = String::new();
    for line in text.trim_start_matches('\u{feff}').split('\n').map(|l| l.trim_end_matches('\r')) {
        if let Some(n) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            name = n.to_lowercase();
            if name != "common" {
                pages.entry(name.clone()).or_insert_with(|| Page { baseline: common.baseline, top: common.top, advance: common.advance, default_width: common.default_width, ..Default::default() });
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let page = if name == "common" { &mut common } else { pages.entry(name.clone()).or_default() };
        let key = key.trim().to_lowercase();
        let number = value.trim().parse::<f32>().ok();
        if let Ok(frame) = key.parse::<usize>() {
            // some widths are garbage the font tool wrote
            if let Some(w) = number.filter(|w| (0.0..1000.0).contains(w)) {
                page.widths.insert(frame, w);
            }
        } else if let Some(row) = key.strip_prefix("line").and_then(|r| r.trim().parse::<usize>().ok()) {
            for (col, c) in value.chars().enumerate() {
                page.chars.insert(c, (row, col));
            }
        } else if let Some(n) = number {
            match key.as_str() {
                "baseline" => page.baseline = n,
                "top" => page.top = n,
                "advanceextrapixels" => page.advance = n,
                "defaultwidth" => page.default_width = Some(n),
                _ => {}
            }
        }
    }
    pages
}

/// "... [main] 15x15 (doubleres).png" -> ("main", 15, 15, 2.0)
fn picture_facts(file: &str) -> Option<(String, usize, usize, f32)> {
    let page = match file.split_once('[') {
        Some((_, rest)) => rest.split_once(']')?.0.to_lowercase(),
        None => "main".into(),
    };
    let (cols, rows) = file.trim_end_matches(".png").split([' ', '(', ')']).find_map(|w| {
        let (a, b) = w.split_once('x')?;
        Some((a.parse().ok()?, b.parse().ok()?))
    })?;
    Some((page, cols, rows, if file.contains("(doubleres)") { 2.0 } else { 1.0 }))
}

/// Half the size: each texel the average of four.
fn halved(img: &Image) -> Image {
    let (w, h) = (img.width as usize, img.height as usize);
    let (hw, hh) = ((w / 2).max(1), (h / 2).max(1));
    let mut out = vec![0u8; hw * hh * 4];
    for y in 0..hh {
        for x in 0..hw {
            let at = |dx: usize, dy: usize| ((y * 2 + dy).min(h - 1) * w + (x * 2 + dx).min(w - 1)) * 4;
            let px = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
            let o = (y * hw + x) * 4;
            // the letters are white: only their opacity varies
            out[o..o + 3].copy_from_slice(&[255; 3]);
            out[o + 3] = (px.iter().map(|&p| img.bytes[p + 3] as u32).sum::<u32>() / 4) as u8;
        }
    }
    Image { bytes: out, width: hw as u16, height: hh as u16 }
}

impl SmFont {
    /// `ini`: the font's .ini; its pictures lie beside it.
    pub fn load(ini: &Path, size: f32) -> Option<SmFont> {
        let mut pages = parse(&read_text(ini).ok()?);
        let stem = ini.file_stem()?.to_string_lossy().into_owned();
        let mut files: Vec<PathBuf> = std::fs::read_dir(ini.parent()?).ok()?.flatten().map(|e| e.path()).collect();
        files.sort();
        let mut font = SmFont { pages: Vec::new(), glyphs: HashMap::new(), size };
        for want in PAGES {
            for f in &files {
                let name = f.file_name()?.to_string_lossy().into_owned();
                let Some(rest) = name.strip_prefix(&stem) else { continue };
                let Some((page, cols, rows, res)) = picture_facts(rest) else { continue };
                let Some(p) = pages.remove(want).filter(|p| page == want && !p.chars.is_empty()) else { continue };
                let Some(img) = std::fs::read(f).ok().and_then(|b| Image::from_file_with_format(&b, None).ok()) else { continue };
                let (fw, fh) = (img.width as f32 / res / cols as f32, img.height as f32 / res / rows as f32);
                let mut levels = vec![img];
                for _ in 0..2 {
                    levels.push(halved(levels.last().unwrap()));
                }
                let levels = levels
                    .iter()
                    .map(|i| {
                        let t = Texture2D::from_image(i);
                        t.set_filter(FilterMode::Linear);
                        t
                    })
                    .collect();
                let index = font.pages.len();
                font.pages.push((levels, res));
                for (c, (row, col)) in p.chars {
                    let width = p.widths.get(&(row * cols + col)).copied().or(p.default_width).unwrap_or(fw).min(fw);
                    // one more unit each side than the letter, as Font.cpp draws it
                    let drawn = (width + 2.0).min(fw);
                    let g = Glyph { page: index, x: col as f32 * fw + (fw - drawn) / 2.0, y: row as f32 * fh, w: drawn, h: fh, advance: width + p.advance, top: p.top, baseline: p.baseline };
                    font.glyphs.insert(c, g);
                }
                break;
            }
        }
        (!font.glyphs.is_empty()).then_some(font)
    }

    /// Every character of it can be drawn.
    pub fn has(&self, t: &str) -> bool {
        t.chars().all(|c| self.glyphs.contains_key(&c))
    }

    /// Width in font units.
    pub fn measure(&self, t: &str) -> f32 {
        t.chars().filter_map(|c| self.glyphs.get(&c)).map(|g| g.advance).sum()
    }

    /// Draw with the left edge at `x` and the letters' top-to-baseline box
    /// centred on `cy`, in pixels; `sx`/`sy` are pixels per font unit.
    pub fn draw(&self, t: &str, mut x: f32, cy: f32, sx: f32, sy: f32, color: Color) {
        for g in t.chars().filter_map(|c| self.glyphs.get(&c)) {
            let (levels, res) = &self.pages[g.page];
            // the picture nearest the drawn size, never under half of it
            let level = if sy * 4.0 <= *res { 2 } else if sy * 2.0 <= *res { 1 } else { 0 };
            let k = res / (1 << level) as f32;
            let y = cy - (g.baseline + g.top) / 2.0 * sy;
            draw_texture_ex(
                &levels[level],
                x - (g.w - g.advance) / 2.0 * sx,
                y,
                color,
                DrawTextureParams { dest_size: Some(vec2(g.w * sx, g.h * sy)), source: Some(Rect::new(g.x * k, g.y * k, g.w * k, g.h * k)), ..Default::default() },
            );
            x += g.advance * sx;
        }
    }
}

/// A theme's faces.
pub struct Faces {
    /// Common Normal and Common Large
    pub normal: SmFont,
    pub large: SmFont,
    /// Menu Normal and Menu Bold (Rebirth's title and help screens)
    pub menu: Option<(SmFont, SmFont)>,
}

impl Faces {
    /// From a theme's folder; None when its fonts aren't there.
    pub fn load(theme: &Path) -> Option<Faces> {
        let dir = theme.join("Fonts");
        // a .redir names the font, without its ending
        let font = |name: &str, size: f32| {
            let to = read_text(dir.join(format!("{name}.redir"))).ok()?;
            SmFont::load(&dir.join(format!("{}.ini", to.trim())), size)
        };
        Some(Faces { normal: font("Common Normal", 24.0)?, large: font("Common Large", 48.0)?, menu: font("Menu Normal", 48.0).zip(font("Menu Bold", 48.0)) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_widths_lines_and_page_sizes() {
        let p = parse("\u{feff}[common]\r\nBaseline=28\r\nTop=12\r\n[main]\r\nLine  0= !\"\r\nLine 1==a\r\n0=5\r\n3=1717986964\r\n[numbers]\r\nBaseline=43\r\nLine 0=01\r\n");
        let m = &p["main"];
        assert_eq!((m.baseline, m.top), (28.0, 12.0));
        assert_eq!((m.chars[&' '], m.chars[&'='], m.chars[&'a']), ((0, 0), (1, 0), (1, 1)));
        assert_eq!((m.widths.get(&0), m.widths.get(&3)), (Some(&5.0), None));
        assert_eq!((p["numbers"].baseline, p["numbers"].top), (43.0, 12.0));
    }

    #[test]
    fn reads_the_frames_from_a_file_name() {
        assert_eq!(picture_facts(" [main] 15x15 (doubleres).png"), Some(("main".into(), 15, 15, 2.0)));
        assert_eq!(picture_facts(" [symbol3] 16x6.png"), Some(("symbol3".into(), 16, 6, 1.0)));
        assert_eq!(picture_facts(" [main-stroke] 15x15 (doubleres).png").unwrap().0, "main-stroke");
    }
}
