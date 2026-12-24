//! Builds the icon of the program and the logos for the Microsoft Store from the same shapes as the widget.
//!   cargo run --example icon

mod shared;

use budsbar::gfx::{Canvas, Color, Gfx, Rect};
use budsbar::icons::{self, Fill};
use budsbar::models::Form;
use shared::save;
use windows::core::Result;

fn main() -> Result<()> {
    let gfx = Gfx::new(budsbar::lang::Lang::ENGLISH)?;
    save(&badge(&gfx, 256)?, "assets", "logo");
    let mut images = Vec::new();
    for size in [16, 20, 24, 32, 40, 48, 64] {
        images.push((size, bitmap(&badge(&gfx, size)?)));
    }
    images.push((256, std::fs::read("assets/logo.png")?));

    let mut ico = Vec::new();
    ico.extend([0u8, 0, 1, 0]);
    ico.extend((images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len();
    for (size, data) in &images {
        ico.extend([*size as u8, *size as u8, 0, 0, 1, 0, 32, 0]); // 256 is written as 0
        ico.extend((data.len() as u32).to_le_bytes());
        ico.extend((offset as u32).to_le_bytes());
        offset += data.len();
    }
    images.iter().for_each(|(_, data)| ico.extend(data));
    std::fs::write("assets/budsbar.ico", ico)?;

    // The names are what the package manifest and the Store expect.
    for scale in [100, 200, 400] {
        let of = |size: i32| size * scale / 100;
        save(&badge(&gfx, of(50))?, "assets/store", &format!("StoreLogo.scale-{scale}"));
        save(&badge(&gfx, of(44))?, "assets/store", &format!("Square44x44Logo.scale-{scale}"));
        save(&tile(&gfx, of(150))?, "assets/store", &format!("Square150x150Logo.scale-{scale}"));
    }
    for size in [16, 24, 32, 48, 256] {
        for look in ["unplated", "lightunplated"] {
            let name = format!("Square44x44Logo.targetsize-{size}_altform-{look}");
            save(&badge(&gfx, size)?, "assets/store", &name);
        }
    }
    save(&badge(&gfx, 300)?, "assets/store", "listing-300");
    Ok(())
}

/// A dark square with an earbud.
fn badge(gfx: &Gfx, size: i32) -> Result<Canvas> {
    let mut c = Canvas::new(gfx, size, size, 1.0)?;
    let k = size as f32 / 24.0;
    c.paint(Color(0.0, 0.0, 0.0, 0.0), |c| {
        c.fill(Rect::new(0.0, 0.0, 24.0 * k, 24.0 * k), 6.0 * k, Color::hex(0x1F2328, 1.0));
        earbud(c, (0.0, 0.0), k);
    });
    Ok(c)
}

/// The same earbud without the square: tiles bring their own background.
fn tile(gfx: &Gfx, size: i32) -> Result<Canvas> {
    let mut c = Canvas::new(gfx, size, size, 1.0)?;
    let k = size as f32 / 48.0;
    c.paint(Color(0.0, 0.0, 0.0, 0.0), |c| earbud(c, (12.0 * k, 12.0 * k), k));
    Ok(c)
}

/// One earbud: a pair in a square comes out small and looks like a pair of eyes.
fn earbud(c: &mut Canvas, at: (f32, f32), k: f32) {
    let fill = Fill { level: 1.0, color: Color::hex(0xFFFFFF, 1.0), empty: Color::hex(0xFFFFFF, 0.45) };
    let unit = 15.6 / icons::HEIGHT;
    let left = (24.0 - icons::width(Form::Bean) * unit) / 2.0;
    icons::bud(c, Form::Bean, false, (at.0 + left * k, at.1 + 4.2 * k), unit * k, fill);
}

/// A picture inside an ico: bitmap header, rows from the bottom up and an empty mask.
fn bitmap(c: &Canvas) -> Vec<u8> {
    let size = c.width;
    let mut out = Vec::new();
    out.extend(40u32.to_le_bytes());
    out.extend(size.to_le_bytes());
    out.extend((size * 2).to_le_bytes());
    out.extend([1u8, 0, 32, 0]);
    out.extend([0u8; 24]);
    for row in c.pixels().chunks((size * 4) as usize).rev() {
        for p in row.chunks(4) {
            // In an ico the color is not multiplied by the alpha.
            let a = p[3] as u32;
            let un = |v: u8| (v as u32 * 255).checked_div(a).unwrap_or(0).min(255) as u8;
            out.extend([un(p[0]), un(p[1]), un(p[2]), p[3]]);
        }
    }
    let mask_row = (size as usize).div_ceil(32) * 4;
    out.resize(out.len() + mask_row * size as usize, 0);
    out
}
