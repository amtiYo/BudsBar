//! Собирает assets/budsbar.ico из той же фигуры, что и виджет.
//!   cargo run --example icon

use budsbar::gfx::{Canvas, Color, Gfx, Rect};

fn main() -> windows::core::Result<()> {
    let gfx = Gfx::new()?;
    let images: Vec<(i32, Vec<u8>)> = [16, 20, 24, 32, 40, 48, 64, 256]
        .into_iter()
        .map(|size| Ok((size, draw(&gfx, size)?)))
        .collect::<windows::core::Result<_>>()?;

    let mut ico = Vec::new();
    ico.extend([0u8, 0, 1, 0]);
    ico.extend((images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len();
    for (size, data) in &images {
        ico.extend([*size as u8, *size as u8, 0, 0, 1, 0, 32, 0]); // 256 записывается как 0
        ico.extend((data.len() as u32).to_le_bytes());
        ico.extend((offset as u32).to_le_bytes());
        offset += data.len();
    }
    images.iter().for_each(|(_, data)| ico.extend(data));
    std::fs::create_dir_all("assets").unwrap();
    std::fs::write("assets/budsbar.ico", ico).unwrap();
    Ok(())
}

/// Картинка внутри ico: заголовок битмапа, строки снизу вверх и пустая маска.
fn draw(gfx: &Gfx, size: i32) -> windows::core::Result<Vec<u8>> {
    let mut c = Canvas::new(gfx, size, size, 1.0)?;
    let k = size as f32 / 24.0;
    c.paint(Color(0.0, 0.0, 0.0, 0.0), |c| {
        c.fill(Rect::new(0.0, 0.0, 24.0 * k, 24.0 * k), 6.0 * k, Color::hex(0x1F2328, 1.0));
        for (x, stem) in [(3.4, 3.4), (12.4, 17.2)] {
            let bud = [
                Rect::new(x * k, 4.4 * k, 8.2 * k, 8.8 * k),
                Rect::new(stem * k, 7.6 * k, 3.4 * k, 12.0 * k),
            ];
            c.fill_union(&bud, Color::hex(0xFFFFFF, 0.30));
            c.clipped(Rect::new(x * k, 10.2 * k, 9.0 * k, 14.0 * k), |c| {
                c.fill_union(&bud, Color::hex(0xFFFFFF, 1.0));
            });
        }
    });
    let mut out = Vec::new();
    out.extend(40u32.to_le_bytes());
    out.extend(size.to_le_bytes());
    out.extend((size * 2).to_le_bytes());
    out.extend([1u8, 0, 32, 0]);
    out.extend([0u8; 24]);
    for row in c.pixels().chunks((size * 4) as usize).rev() {
        for p in row.chunks(4) {
            // В ico прозрачность не умножена на цвет.
            let a = p[3] as u32;
            let un = |v: u8| if a == 0 { 0 } else { (v as u32 * 255 / a).min(255) as u8 };
            out.extend([un(p[0]), un(p[1]), un(p[2]), p[3]]);
        }
    }
    let mask_row = (size as usize).div_ceil(32) * 4;
    out.resize(out.len() + mask_row * size as usize, 0);
    Ok(out)
}
