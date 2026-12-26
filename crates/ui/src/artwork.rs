// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Resolution-independent pictograms and the welcome illustration.
use crate::theme::Palette;
use egui::{Atom, Color32 as C, Painter, Pos2, Rect, Shape, Stroke, Ui, Vec2, vec2};

pub const INK: C = C::from_rgb(19, 29, 59);
pub const MINT: C = C::from_rgb(83, 233, 200);
const GOLD: C = C::from_rgb(255, 182, 52);
const VIOLET: C = C::from_rgb(127, 114, 252);

#[derive(Clone, Copy)]
pub enum Icon {
    Open,
    Plus,
    Extract,
    Pick,
    Verify,
    Preview,
    Trash,
    Info,
    Sun,
    Moon,
    Folder,
    File,
    Logo,
    Search,
}

pub fn icon(kind: Icon, color: C, size: f32) -> Atom<'static> {
    Atom::paint(Vec2::splat(size), move |ui, args| {
        let p = ui.painter();
        let k = size / 24.;
        let at = |x: f32, y: f32| args.rect.min + vec2(x, y) * k;
        let pen = Stroke::new(1.95 * k, color);
        let line = |pts: &[(f32, f32)]| {
            p.add(Shape::line(pts.iter().map(|&(x, y)| at(x, y)).collect(), pen));
        };
        let circle = |x, y, r: f32| {
            p.circle_stroke(at(x, y), k * r, pen);
        };
        let fill = |x, y, w: f32, h: f32, r: u8, c| {
            p.rect_filled(Rect::from_min_size(at(x, y), k * vec2(w, h)), r, c);
        };
        match kind {
            Icon::Logo => {
                fill(0., 0., 24., 24., 9, MINT);
                for i in 0..6 {
                    fill(if i % 2 == 0 { 9. } else { 12. }, i as f32 * 2., 3., 1.85, 0, INK);
                }
                fill(8.5, 12., 7., 8.5, 2, INK);
                fill(10.5, 16., 3., 2.5, 1, MINT);
            }
            Icon::Folder | Icon::Open => {
                if matches!(kind, Icon::Folder) {
                    fill(1., 4., 10., 7., 2, C::from_rgb(235, 143, 40));
                    fill(1., 6.5, 22., 14., 2, GOLD);
                    fill(2., 8., 20., 2., 1, C::from_rgb(255, 208, 92));
                } else {
                    line(&[(2., 19.), (2., 5.), (9., 5.), (12., 8.), (20., 8.), (20., 11.)]);
                    line(&[(2., 19.), (6., 11.), (23., 11.), (19., 19.), (2., 19.)]);
                }
            }
            Icon::File => {
                fill(4., 2., 16., 20., 3, color);
                line_white(p, at(8., 11.), 8. * k, k);
                line_white(p, at(8., 15.), 5. * k, k);
            }
            Icon::Plus => {
                line(&[(4., 12.), (20., 12.)]);
                line(&[(12., 4.), (12., 20.)]);
            }
            Icon::Extract | Icon::Pick => {
                line(&[(12., 2.), (12., 15.)]);
                line(&[(6., 9.), (12., 15.), (18., 9.)]);
                if matches!(kind, Icon::Extract) {
                    line(&[(3., 14.), (3., 20.), (21., 20.), (21., 14.)]);
                } else {
                    for x in [3., 10., 17.] {
                        line(&[(x, 20.), (x + 4., 20.)]);
                    }
                }
            }
            Icon::Verify => {
                line(&[(12., 2.), (21., 5.), (20., 14.), (17., 19.), (12., 22.), (7., 19.), (4., 14.), (3., 5.), (12., 2.)]);
                line(&[(8., 12.), (11., 15.), (16., 9.)]);
            }
            Icon::Preview => {
                line(&[(1., 12.), (5., 7.), (9., 5.), (15., 5.), (19., 7.), (23., 12.), (19., 17.), (15., 19.), (9., 19.), (5., 17.), (1., 12.)]);
                circle(12., 12., 3.);
            }
            Icon::Trash => {
                line(&[(3., 6.), (21., 6.)]);
                line(&[(6., 6.), (7., 21.), (17., 21.), (18., 6.)]);
                line(&[(9., 5.), (9., 3.), (15., 3.), (15., 5.)]);
                for x in [10., 14.] {
                    line(&[(x, 9.), (x, 17.)]);
                }
            }
            Icon::Info => {
                circle(12., 12., 9.5);
                line(&[(12., 11.), (12., 17.)]);
                p.circle_filled(at(12., 7.), k * 1.3, color);
            }
            Icon::Sun => {
                circle(12., 12., 4.5);
                for i in 0..8 {
                    let v = Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4);
                    p.line_segment([at(12., 12.) + v * 7. * k, at(12., 12.) + v * 11. * k], pen);
                }
            }
            Icon::Moon => line(&[
                (11., 2.),
                (6., 4.),
                (3., 8.),
                (3., 15.),
                (6., 19.),
                (10., 21.),
                (16., 21.),
                (20., 18.),
                (22., 14.),
                (17., 15.),
                (12., 13.),
                (9., 8.),
                (11., 2.),
            ]),
            Icon::Search => {
                circle(10., 10., 7.);
                line(&[(15., 15.), (22., 22.)]);
            }
        }
    })
}

fn line_white(p: &Painter, start: Pos2, w: f32, k: f32) {
    p.line_segment([start, start + vec2(w, 0.)], Stroke::new(1.6 * k, C::WHITE));
}

pub fn file_color(name: &str) -> C {
    match name.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
        "pdf" | "ppt" | "pptx" | "odp" => C::from_rgb(232, 88, 102),
        "csv" | "xls" | "xlsx" | "ods" => C::from_rgb(20, 168, 133),
        "svg" | "png" | "jpg" | "jpeg" | "gif" | "webp" => VIOLET,
        "zip" | "7z" | "gz" | "tar" => C::from_rgb(230, 136, 35),
        _ => C::from_rgb(67, 133, 229),
    }
}

/// A zipped folder, papers and two orbiting file tiles. Coordinates are in design points.
pub fn illustration(ui: &mut Ui, height: f32, palette: Palette) {
    let (area, _) = ui.allocate_exact_size(vec2(height * 2.35, height), egui::Sense::hover());
    let p = ui.painter();
    let k = height / 200.;
    let pt = |x: f32, y: f32| area.center() + vec2(x, y) * k;
    let box_at = |x, y, w, h, r: f32, c| {
        p.rect_filled(Rect::from_min_size(pt(x, y), vec2(w, h) * k), (r * k) as u8, c);
    };
    let poly = |points: &[(f32, f32)], color| {
        p.add(Shape::convex_polygon(points.iter().map(|&(x, y)| pt(x, y)).collect(), color, Stroke::NONE));
    };
    let ellipse = |w, h, y, color| {
        p.add(Shape::ellipse_filled(pt(0., y), vec2(w, h) * k, color));
    };
    ellipse(127., 84., 0., palette.selection);
    p.add(Shape::ellipse_stroke(pt(0., 0.), vec2(178., 68.) * k, Stroke::new(1.5, palette.border)));
    for (x, y, r, col) in [
        (-171., -32., 7., VIOLET),
        (135., -57., 6., GOLD),
        (103., 72., 5., VIOLET),
        (-103., -70., 4., GOLD),
        (-160., 46., 5., MINT),
        (189., 17., 3., MINT),
    ] {
        p.circle_filled(pt(x, y), r * k, col);
    }
    for (x, y, r) in [(-125., -49., 10.), (181., -31., 13.), (-69., -87., 6.), (-188., 8., 7.), (122., 44., 9.)] {
        poly(&[(x - r, y), (x, y + r * 0.32), (x + r, y), (x, y - r * 0.32)], VIOLET);
        poly(&[(x, y - r), (x + r * 0.32, y), (x, y + r), (x - r * 0.32, y)], VIOLET);
    }
    ellipse(100., 8., 77., C::from_black_alpha(22));
    let orange = C::from_rgb(237, 132, 27);
    box_at(-87., -50., 174., 124., 12., orange);
    box_at(-87., -65., 77., 39., 10., orange);
    poly(&[(-30., -65.), (-15., -65.), (4., -47.), (-30., -47.)], orange);
    box_at(-72., -43., 144., 101., 7., C::from_rgb(255, 216, 119));
    box_at(-59., -57., 116., 95., 6., C::from_rgb(184, 200, 255));
    box_at(-47., -76., 94., 126., 6., C::WHITE);
    box_at(-34., -62., 28., 7., 3., VIOLET);
    for (i, w) in [64., 50., 58.].iter().enumerate() {
        box_at(-34., -46. + i as f32 * 10., *w, 4., 2., C::from_rgb(196, 207, 239));
    }
    box_at(-93., -20., 186., 94., 13., GOLD);
    box_at(-93., -20., 186., 37., 12., C::from_rgb(255, 203, 80));
    box_at(-93., -8., 186., 32., 0., C::from_rgb(255, 203, 80));
    poly(&[(-93., 24.), (93., -2.), (93., 25.), (-93., 25.)], GOLD);
    box_at(-90., -20., 180., 4., 2., C::from_rgb(255, 225, 129));
    box_at(-13., -20., 26., 94., 0., INK);
    for i in 0..14 {
        box_at(if i % 2 == 0 { -9. } else { 0. }, -20. + i as f32 * 6.8, 9., 5., 1., C::from_rgb(192, 207, 249));
    }
    box_at(-18., 13., 36., 30., 8., INK);
    box_at(-14., 16., 28., 21., 6., C::WHITE);
    box_at(-11., 22., 22., 35., 6., INK);
    box_at(-8., 24., 16., 30., 4., MINT);
    box_at(-4., 41., 8., 8., 2., INK);
    for (x, y, c) in [(-145., 14., VIOLET), (138., -20., C::from_rgb(21, 179, 156))] {
        box_at(x - 20., y - 17., 46., 46., 12., C::from_black_alpha(24));
        box_at(x - 23., y - 23., 46., 46., 12., c);
        if x < 0. {
            p.circle_filled(pt(x + 7., y - 8.), 4. * k, C::WHITE);
            poly(&[(x - 15., y + 10.), (x - 5., y - 5.), (x + 6., y + 10.)], C::WHITE);
            poly(&[(x - 1., y + 10.), (x + 8., y + 1.), (x + 15., y + 10.)], C::WHITE);
        } else {
            for (i, w) in [23., 18., 12.].iter().enumerate() {
                box_at(x - 11., y - 9. + i as f32 * 8., *w, 3., 1., C::WHITE);
            }
        }
    }
}
