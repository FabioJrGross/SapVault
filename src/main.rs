#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod i18n;
mod model;
mod sap;
mod settings;
mod vault;

fn main() -> eframe::Result {
	let options = eframe::NativeOptions {
		viewport: eframe::egui::ViewportBuilder::default()
			.with_icon(build_lock_icon())
			.with_inner_size([1120.0, 760.0]),
		..Default::default()
	};

    eframe::run_native(
        "SAP Vault",
        options,
        Box::new(|creation_context| Ok(Box::new(app::SapVaultApp::new(creation_context)))),
    )
}

fn build_lock_icon() -> eframe::egui::IconData {
    let size = 32_usize;
    let mut rgba = vec![0_u8; size * size * 4];

    // Cores do tema do SAP Vault
    let bg = [17_u8, 25_u8, 42_u8, 255_u8];       // SIDEBAR
    let border = [44_u8, 58_u8, 84_u8, 255_u8];   // BORDER
    let accent = [46_u8, 204_u8, 154_u8, 255_u8]; // ACCENT (verde-água)

    let set_px = |buf: &mut [u8], x: usize, y: usize, c: [u8; 4]| {
        if x < size && y < size {
            let i = (y * size + x) * 4;
            buf[i..i + 4].copy_from_slice(&c);
        }
    };

    // Fundo com cantos arredondados
    for y in 0..size {
        for x in 0..size {
            let dx = x.min(size - 1 - x);
            let dy = y.min(size - 1 - y);
            if dx + dy < 4 {
                continue; // canto transparente
            }
            let is_border = x == 0 || x == size - 1 || y == 0 || y == size - 1 || dx + dy == 4;
            set_px(&mut rgba, x, y, if is_border { border } else { bg });
        }
    }

    // Arco do cadeado (parte de cima)
    for y in 6..15 {
        for x in 10..22 {
            let in_outer = (x >= 10 && x <= 21) && (y >= 6);
            let in_inner = (x >= 13 && x <= 18) && (y >= 9);
            if in_outer && !in_inner {
                // Arredonda o topo
                if y == 6 && (x < 12 || x > 19) {
                    continue;
                }
                set_px(&mut rgba, x, y, accent);
            }
        }
    }

    // Corpo do cadeado
    for y in 14..26 {
        for x in 7..25 {
            // Furo da fechadura no meio
            let keyhole = (x >= 15 && x <= 16) && (y >= 18 && y <= 22);
            set_px(&mut rgba, x, y, if keyhole { bg } else { accent });
        }
    }

    eframe::egui::IconData {
        rgba,
        width: size as u32,
        height: size as u32,
    }
}