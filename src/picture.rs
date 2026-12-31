//! Pictures that a model cannot read or make by itself: SVG in, sprites out.
use anyhow::{Context, Result, ensure};
use resvg::{
    tiny_skia::{Color, Pixmap, Transform},
    usvg::{FontdbResolver, ImageHrefResolver, Options, Resolvers, Tree},
};
use std::collections::BTreeMap;

/// The longer side of a drawing given to a model.
const SIDE: f32 = 1024.;
const COLOURS: usize = 24;

/// Draw an SVG on white, as PNG.
pub fn svg(content: &[u8]) -> Result<Vec<u8>> {
    let fonts = FontdbResolver::system();
    let resolvers = Resolvers {
        // A drawing must not make us open other files.
        image_href: ImageHrefResolver {
            resolve_string: Box::new(|_, _, _| None),
            ..ImageHrefResolver::default()
        },
        font: &fonts,
    };
    let tree = Tree::from_data(content, &Options::default(), &resolvers);
    let tree = tree.context("not a valid SVG")?;
    let size = tree.size();
    let scale = SIDE / size.width().max(size.height());
    let side = |v: f32| ((v * scale).round() as u32).max(1);
    let mut picture = Pixmap::new(side(size.width()), side(size.height())).context("empty SVG")?;
    picture.fill(Color::WHITE);
    let scale = Transform::from_scale(scale, scale);
    resvg::render(&tree, scale, &mut picture.as_mut());
    Ok(picture.encode_png()?)
}

type Rgb = [u8; 3];

/// Reduce the figure of a PNG without background to `side` × `side` real pixels.
pub fn sprite(png: &[u8], side: u32) -> Result<Vec<u8>> {
    let picture = Pixmap::decode_png(png).context("the server did not send a PNG")?;
    // `None` where there is no figure.
    let at = |x: u32, y: u32| -> Option<Rgb> {
        let p = picture.pixel(x, y)?.demultiply();
        (p.alpha() > 127).then(|| [p.red(), p.green(), p.blue()])
    };
    let solid = (0..picture.height())
        .flat_map(|y| (0..picture.width()).map(move |x| (x, y)))
        .filter(|(x, y)| at(*x, *y).is_some());
    let edges = solid.fold(None, |edges, (x, y)| {
        let (left, top, right, bottom) = edges.unwrap_or((x, y, x, y));
        Some((left.min(x), top.min(y), right.max(x), bottom.max(y)))
    });
    let (left, top, right, bottom) = edges.context("no figure to cut out; try again")?;
    let (width, height) = (right - left + 1, bottom - top + 1);
    let scale = f64::from(width.max(height)) / f64::from(side);
    let small = |v: u32| ((f64::from(v) / scale).round() as u32).clamp(1, side);
    let (columns, rows) = (small(width), small(height));

    let mut pixels = vec![];
    for row in 0..rows {
        for column in 0..columns {
            let range = |i: u32| {
                let from = (f64::from(i) * scale) as u32;
                from..((f64::from(i + 1) * scale) as u32).max(from + 1)
            };
            let place: Vec<_> = range(row)
                .flat_map(|y| range(column).map(move |x| (x, y)))
                .map(|(x, y)| at(left + x, top + y))
                .collect();
            let figure: Vec<Rgb> = place.iter().flatten().copied().collect();
            if figure.len() * 2 > place.len() {
                pixels.push((column, row, most_common(&figure)));
            }
        }
    }
    let palette = palette(&pixels.iter().map(|p| p.2).collect::<Vec<_>>());
    // Standing on the bottom, in the middle.
    let (x0, y0) = ((side - columns) / 2, side - rows);
    let mut out = Pixmap::new(side, side).context("the sprite needs a size")?;
    for (x, y, color) in pixels {
        let [r, g, b] = nearest(&palette, color);
        let i = ((y0 + y) * side + x0 + x) as usize * 4;
        out.data_mut()[i..i + 4].copy_from_slice(&[r, g, b, 255]);
    }
    Ok(out.encode_png()?)
}

/// The most common colour rather than the average, which would blur the outlines.
fn most_common(colors: &[Rgb]) -> Rgb {
    let mut groups: BTreeMap<Rgb, Vec<Rgb>> = BTreeMap::new();
    for color in colors {
        groups
            .entry(color.map(|v| v / 32))
            .or_default()
            .push(*color);
    }
    let largest = groups.into_values().max_by_key(Vec::len);
    average(&largest.unwrap_or_default())
}
fn average(colors: &[Rgb]) -> Rgb {
    let total = colors.len().max(1);
    [0, 1, 2].map(|i| (colors.iter().map(|c| usize::from(c[i])).sum::<usize>() / total) as u8)
}
fn distance(a: Rgb, b: Rgb) -> u32 {
    let one = |i: usize| u32::from(a[i].abs_diff(b[i])).pow(2);
    one(0) + one(1) + one(2)
}
fn nearest(palette: &[Rgb], color: Rgb) -> Rgb {
    let found = palette.iter().min_by_key(|p| distance(**p, color));
    found.copied().unwrap_or(color)
}
/// At most `COLOURS` colours that stand for all of them.
fn palette(colors: &[Rgb]) -> Vec<Rgb> {
    let mut chosen = vec![average(colors)];
    // Begin with the colours farthest from the ones already chosen.
    while chosen.len() < COLOURS {
        let far = |c: &Rgb| distance(nearest(&chosen, *c), *c);
        match colors.iter().max_by_key(|c| far(c)) {
            Some(c) if far(c) > 0 => chosen.push(*c),
            _ => break,
        }
    }
    for _ in 0..8 {
        let mut groups: BTreeMap<Rgb, Vec<Rgb>> = BTreeMap::new();
        for color in colors {
            groups
                .entry(nearest(&chosen, *color))
                .or_default()
                .push(*color);
        }
        chosen = groups.values().map(|g| average(g)).collect();
    }
    chosen
}

/// Refuse a size before the model works for it.
pub fn check_side(side: u32) -> Result<()> {
    ensure!((8..=256).contains(&side), "sprite goes from 8 to 256");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_svg_is_drawn_on_white_and_opens_nothing() {
        let secret = tempfile::NamedTempFile::with_suffix(".png").unwrap();
        let mut blue = Pixmap::new(4, 4).unwrap();
        blue.fill(Color::from_rgba8(0, 0, 255, 255));
        blue.save_png(secret.path()).unwrap();
        let text = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 10"><rect width="10" height="10" fill="#f00"/><image x="10" width="10" height="10" href="{}"/></svg>"##,
            secret.path().display()
        );
        let drawn = Pixmap::decode_png(&svg(text.as_bytes()).unwrap()).unwrap();
        assert_eq!((drawn.width(), drawn.height()), (1024, 512));
        let color = |x| drawn.pixel(x, 256).unwrap().demultiply();
        assert_eq!((color(100).red(), color(100).green()), (255, 0));
        assert_eq!((color(900).red(), color(900).blue()), (255, 255));
        assert!(svg(b"<html>").is_err());
    }
    #[test]
    fn a_sprite_has_real_pixels_few_colours_and_no_background() {
        let mut picture = Pixmap::new(200, 300).unwrap();
        // A figure of 80 × 160 with noise, away from the edges.
        for y in 100..260_u32 {
            for x in 50..130_u32 {
                let i = (y * 200 + x) as usize * 4;
                let noise = ((x * 7 + y * 13) % 11) as u8;
                let color = if y < 180 {
                    [200, noise, 0, 255]
                } else {
                    [0, noise, 200, 255]
                };
                picture.data_mut()[i..i + 4].copy_from_slice(&color);
            }
        }
        let small = sprite(&picture.encode_png().unwrap(), 32).unwrap();
        let small = Pixmap::decode_png(&small).unwrap();
        assert_eq!((small.width(), small.height()), (32, 32));
        let solid: Vec<_> = small.pixels().iter().filter(|p| p.alpha() > 0).collect();
        assert_eq!(solid.len(), 16 * 32, "the figure keeps its proportion");
        assert!(solid.iter().all(|p| p.alpha() == 255));
        let colors: std::collections::BTreeSet<_> = solid
            .iter()
            .map(|p| (p.red(), p.green(), p.blue()))
            .collect();
        assert!(colors.len() <= COLOURS, "{colors:?}");
        assert!(
            small.pixel(16, 2).unwrap().red() > 190 && small.pixel(16, 30).unwrap().blue() > 190
        );
        let empty = Pixmap::new(9, 9).unwrap().encode_png().unwrap();
        assert!(
            sprite(&empty, 32)
                .unwrap_err()
                .to_string()
                .contains("no figure")
        );
    }
}
