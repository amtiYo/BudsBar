//! Pictures of headphones and cases. Each is made of ovals and rounded blocks in a cell 18 units high.

use crate::gfx::{Canvas, Color, Piece, Rect};
use crate::models::{CaseShape, Form};

const fn oval(x: f32, y: f32, w: f32, h: f32) -> Piece {
    Piece::oval(x, y, w, h)
}

const fn block(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Piece {
    Piece::block(x, y, w, h, radius)
}

pub const HEIGHT: f32 = 18.0;

/// The left Buds2 Pro from the sensor side: an egg-shaped body with the tip showing below.
const TIP: Piece = block(5.5, 13.4, 8.4, 7.6, 3.5).turn(24.0);
const SEAM: Piece = oval(7.9, 7.2, 17.6, 14.9).turn(38.0).cut();
const BODY: Piece = oval(7.9, 7.2, 16.0, 13.3).turn(38.0);
/// The slot of the microphone.
const SLIT: Piece = block(10.6, 8.6, 0.95, 3.0, 0.47).turn(18.0).cut();

/// The mesh on the upper outer edge is separated by a thin line and never filled with charge.
static BEAN: [Piece; 5] = [TIP, SEAM, BODY, block(2.94, 3.32, 14.0, 0.7, 0.0).turn(-52.0).cut(), SLIT];
static BEAN_LIT: [Piece; 5] = [TIP, SEAM, BODY, block(0.84, 1.68, 14.0, 6.0, 0.0).turn(-52.0).cut(), SLIT];
/// For the taskbar: there the slot would be a speck of half a pixel, and the line has to be thicker.
static BEAN_SMALL: [Piece; 4] = [TIP, SEAM, BODY, block(3.33, 3.63, 14.0, 1.0, 0.0).turn(-52.0).cut()];
static BEAN_SMALL_LIT: [Piece; 4] = [TIP, SEAM, BODY, block(1.36, 2.09, 14.0, 6.0, 0.0).turn(-52.0).cut()];
static STEM: [Piece; 2] = [block(4.4, 4.9, 8.8, 9.6, 4.3), block(2.0, 10.6, 4.0, 14.8, 2.0)];
static OVER_EAR: [Piece; 5] = [
    oval(9.0, 9.4, 16.4, 17.6),
    oval(9.0, 9.6, 12.4, 13.8).cut(),
    block(9.0, 14.5, 22.0, 9.0, 0.0).cut(),
    block(3.0, 12.9, 5.4, 9.2, 2.4),
    block(15.0, 12.9, 5.4, 9.2, 2.4),
];
static SQUARE_CASE: [Piece; 2] = [block(8.0, 8.0, 16.0, 16.0, 5.4), block(8.0, 8.0, 5.6, 1.0, 0.5).cut()];
static POCKET_CASE: [Piece; 3] =
    [block(9.0, 8.0, 18.0, 13.0, 4.6), block(9.0, 6.4, 30.0, 0.7, 0.0).cut(), oval(9.0, 9.6, 1.2, 1.2).cut()];

/// What to fill with: the level from 0 to 1, the color of the charge and the color of the empty part.
#[derive(Clone, Copy)]
pub struct Fill {
    pub level: f32,
    pub color: Color,
    pub empty: Color,
}

/// `outline` is the silhouette in the color of the empty part, `lit` covers it up to the charge level.
/// Whatever is missing in `lit` always keeps the color of the empty part.
fn draw(
    c: &mut Canvas,
    outline: &'static [Piece],
    lit: &'static [Piece],
    at: (f32, f32),
    k: f32,
    mirror: Option<f32>,
    f: Fill,
) {
    let (Ok(outline), Ok(lit)) = (c.gfx().shape(outline), c.gfx().shape(lit)) else { return };
    let (x, y, w, h) = outline.bounds();
    c.shape(&outline, at, k, mirror, f.empty);
    if f.level > 0.0 {
        // Less than two pixels can't be seen on a rounded bottom.
        let filled = (h * k * f.level).max(2.5);
        let clip = Rect::new(at.0 + x * k - 2.0, at.1 + (y + h) * k - filled, (x + w) * k + 4.0, filled + 1.0);
        c.clipped(clip, |c| c.shape(&lit, at, k, mirror, f.color));
    }
}

/// Width of one earbud or of whole over-ear headphones.
pub fn width(form: Form) -> f32 {
    match form {
        Form::Bean => 15.8,
        Form::Stem => 8.8,
        Form::OverEar => 18.0,
    }
}

/// One earbud of a pair.
pub fn bud(c: &mut Canvas, form: Form, right: bool, at: (f32, f32), k: f32, f: Fill) {
    let (outline, lit): (&'static [Piece], &'static [Piece]) = match form {
        Form::Bean if k * c.scale < 1.6 => (&BEAN_SMALL, &BEAN_SMALL_LIT),
        Form::Bean => (&BEAN, &BEAN_LIT),
        Form::Stem => (&STEM, &STEM),
        Form::OverEar => (&OVER_EAR, &OVER_EAR),
    };
    draw(c, outline, lit, at, k, right.then(|| width(form)), f);
}

/// A pair side by side or whole over-ear headphones. Returns the width.
pub fn whole(c: &mut Canvas, form: Form, at: (f32, f32), k: f32, fills: [Fill; 2]) {
    bud(c, form, false, at, k, fills[0]);
    if form != Form::OverEar {
        bud(c, form, true, (at.0 + (width(form) + gap(form)) * k, at.1), k, fills[1]);
    }
}

fn gap(form: Form) -> f32 {
    if form == Form::Bean { 1.2 } else { 3.0 }
}

pub fn whole_width(form: Form) -> f32 {
    if form == Form::OverEar { width(form) } else { 2.0 * width(form) + gap(form) }
}

pub fn case(c: &mut Canvas, shape: CaseShape, center: f32, y: f32, k: f32, f: Fill) {
    let (pieces, w): (&'static [Piece], f32) = match shape {
        CaseShape::Square => (&SQUARE_CASE, 16.0),
        CaseShape::Pocket => (&POCKET_CASE, 18.0),
    };
    draw(c, pieces, pieces, (center - w * k / 2.0, y + k), k, None, f);
}
