//! The Chromalens GC-MS logo, drawn in code so it can be written at any size: a magnifying glass
//! with Mister Duck's head in the lens, on a pastel rainbow tile.

/// Pastel rainbow stops, from the top-left corner to the bottom-right corner.
const RAINBOW: [(f64, f64, f64); 7] = [
    (255.0, 154.0, 162.0),
    (255.0, 183.0, 178.0),
    (255.0, 218.0, 193.0),
    (226.0, 240.0, 203.0),
    (181.0, 234.0, 215.0),
    (199.0, 206.0, 234.0),
    (224.0, 187.0, 228.0),
];
const HANDLE: (f64, f64, f64) = (122.0, 80.0, 170.0);
const LENS: (f64, f64, f64) = (255.0, 255.0, 255.0);
const INK: (f64, f64, f64) = (70.0, 40.0, 84.0);
const BLUSH: (f64, f64, f64) = (255.0, 128.0, 170.0);
const DUCK_YELLOW: (f64, f64, f64) = (255.0, 214.0, 80.0);
const BILL: (f64, f64, f64) = (255.0, 140.0, 40.0);

/// RGBA pixels for a `size` x `size` logo.
pub fn rgba(size: u32) -> Vec<u8> {
    let s = size as f64;
    let half = s / 2.0;
    let radius = s * 0.24;
    let mut out = vec![0u8; (size * size * 4) as usize];

    // Lens and handle, in icon units (0..1).
    let (cx, cy) = (0.42, 0.42);
    let lens_r = 0.27;
    let ring = 0.065;
    let (h0x, h0y) = (cx + lens_r * 0.75, cy + lens_r * 0.75);
    let (h1x, h1y) = (0.82, 0.82);

    for y in 0..size {
        for x in 0..size {
            let px = x as f64 + 0.5;
            let py = y as f64 + 0.5;

            // Signed distance to the rounded tile (negative inside), in pixels.
            let qx = (px - half).abs() - (half - radius);
            let qy = (py - half).abs() - (half - radius);
            let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
            let dist = outside + qx.max(qy).min(0.0) - radius;
            let alpha = (0.5 - dist).clamp(0.0, 1.0);
            if alpha <= 0.0 {
                continue;
            }

            let fx = px / s;
            let fy = py / s;
            // Rainbow background, running diagonally.
            let mut col = rainbow(((fx + fy) / 2.0).clamp(0.0, 1.0));

            // Distance from the lens centre.
            let d_c = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
            let inner = lens_r - ring;

            // Lens glass.
            let lens_cov = (0.5 - (d_c - inner) * s).clamp(0.0, 1.0);
            col = mix(col, LENS, lens_cov * 0.94);

            // Mister Duck's head inside the lens: a round yellow head, an orange bill, an eye and
            // a rosy cheek.
            if d_c < inner - 0.01 {
                let (hx, hy, hr) = (cx - 0.02, cy, 0.165);
                let dh = ((fx - hx).powi(2) + (fy - hy).powi(2)).sqrt();
                col = mix(col, DUCK_YELLOW, (0.5 - (dh - hr) * s).clamp(0.0, 1.0));
                // The bill sits on the right edge of the head and stays inside the lens.
                if in_triangle(fx, fy, (cx + 0.12, cy - 0.035), (cx + 0.20, cy + 0.005), (cx + 0.12, cy + 0.045)) {
                    col = BILL;
                }
                let de = ((fx - (cx + 0.04)).powi(2) + (fy - (cy - 0.05)).powi(2)).sqrt();
                col = mix(col, INK, (0.5 - (de - 0.02) * s).clamp(0.0, 1.0));
                let db = ((fx - (cx - 0.07)).powi(2) + (fy - (cy + 0.05)).powi(2)).sqrt();
                col = mix(col, BLUSH, (0.5 - (db - 0.025) * s).clamp(0.0, 1.0) * 0.7);
            }

            // Ring of the lens.
            let ring_d = (d_c - (lens_r - ring / 2.0)).abs() - ring / 2.0;
            col = mix(col, HANDLE, (0.5 - ring_d * s).clamp(0.0, 1.0));

            // Handle: a rounded bar from the ring to the bottom-right corner.
            let hd = segment_distance(fx, fy, h0x, h0y, h1x, h1y) - 0.05;
            col = mix(col, HANDLE, (0.5 - hd * s).clamp(0.0, 1.0));

            let idx = ((y * size + x) * 4) as usize;
            out[idx] = col.0.round().clamp(0.0, 255.0) as u8;
            out[idx + 1] = col.1.round().clamp(0.0, 255.0) as u8;
            out[idx + 2] = col.2.round().clamp(0.0, 255.0) as u8;
            out[idx + 3] = (alpha * 255.0).round() as u8;
        }
    }
    out
}

/// The pastel rainbow colour at position `t` (0 to 1).
fn rainbow(t: f64) -> (f64, f64, f64) {
    let last = (RAINBOW.len() - 1) as f64;
    let x = t.clamp(0.0, 1.0) * last;
    let i = (x.floor() as usize).min(RAINBOW.len() - 2);
    mix(RAINBOW[i], RAINBOW[i + 1], x - i as f64)
}

/// True when (px, py) lies inside the triangle abc.
fn in_triangle(px: f64, py: f64, a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> bool {
    let side = |p1: (f64, f64), p2: (f64, f64)| (px - p2.0) * (p1.1 - p2.1) - (p1.0 - p2.0) * (py - p2.1);
    let d1 = side(a, b);
    let d2 = side(b, c);
    let d3 = side(c, a);
    let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_neg && has_pos)
}

fn segment_distance(px: f64, py: f64, ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let (vx, vy) = (bx - ax, by - ay);
    let (wx, wy) = (px - ax, py - ay);
    let t = ((wx * vx + wy * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0);
    let (dx, dy) = (ax + vx * t - px, ay + vy * t - py);
    (dx * dx + dy * dy).sqrt()
}

fn mix(a: (f64, f64, f64), b: (f64, f64, f64), t: f64) -> (f64, f64, f64) {
    let t = t.clamp(0.0, 1.0);
    (
        a.0 + (b.0 - a.0) * t,
        a.1 + (b.1 - a.1) * t,
        a.2 + (b.2 - a.2) * t,
    )
}
