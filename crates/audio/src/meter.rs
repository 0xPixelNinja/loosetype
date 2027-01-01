//! The input level shown while listening.

use loosetype_contracts::limits::SAMPLE_RATE;

/// Samples behind one level, about 20 levels a second.
pub const WINDOW: usize = SAMPLE_RATE as usize / 20;
const FLOOR_DB: f32 = -60.0;

/// 0 to 1 on a decibel scale, from quiet room to full scale.
pub fn level(window: &[f32]) -> f32 {
    let power = window.iter().map(|s| s * s).sum::<f32>() / window.len().max(1) as f32;
    let db = 10.0 * power.log10();
    (1.0 - db / FLOOR_DB).clamp(0.0, 1.0)
}
