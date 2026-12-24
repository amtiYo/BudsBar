//! Builds assets/budsbar.ico from the same shapes as the widget.
//!   cargo run --example icon

use budsbar::gfx::{Canvas, Color, Gfx, Rect};
use budsbar::icons::{self, Fill};
use budsbar::models::Form;

fn main() -> windows::core::Result<()> {
    let gfx = Gfx::new(budsbar::lang::Lang::ENGLISH)?;
    let images: Vec<(i32, Vec<u8>)> = [16, 20, 24, 32, 40, 48, 64, 256]
        .into_iter()
        .map(|size| Ok((size, draw(&gfx, size)?)))
        .collect::<windows::core::Result<_>>()?;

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
    std::fs::create_dir_all("assets").unwrap();
    std::fs::write("assets/budsbar.ico", ico).unwrap();
    Ok(())
}

/// A picture inside an ico: bitmap header, rows from the bottom up and an empty mask.
fn draw(gfx: &Gfx, size: i32) -> windows::core::Result<Vec<u8>> {
    let mut c = Canvas::new(gfx, size, size, 1.0)?;
    let k = size as f32 / 24.0;
    c.paint(Color(0.0, 0.0, 0.0, 0.0), |c| {
        c.fill(Rect::new(0.0, 0.0, 24.0 * k, 24.0 * k), 6.0 * k, Color::hex(0x1F2328, 1.0));
        // One earbud: a pair in a square comes out small and looks like a pair of eyes.
        let fill = Fill { level: 1.0, color: Color::hex(0xFFFFFF, 1.0), empty: Color::hex(0xFFFFFF, 0.45) };
        let unit = 15.6 / icons::HEIGHT;
        let left = (24.0 - icons::width(Form::Bean) * unit) / 2.0;
        icons::bud(c, Form::Bean, false, (left * k, 4.2 * k), unit * k, fill);
    });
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
            let un = |v: u8| if a == 0 { 0 } else { (v as u32 * 255 / a).min(255) as u8 };
            out.extend([un(p[0]), un(p[1]), un(p[2]), p[3]]);
        }
    }
    let mask_row = (size as usize).div_ceil(32) * 4;
    out.resize(out.len() + mask_row * size as usize, 0);
    Ok(out)
}
