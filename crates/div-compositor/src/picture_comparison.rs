//! Diagnostics for premultiplied, top-down sRGB RGBA. No tolerances are
//! applied to the changed-pixel count or the sum of absolute differences.

#[cfg(feature = "vulkan-comparison")]
pub mod edges;

#[derive(Debug, Default)]
pub struct PictureDifference {
    pub changed: usize,
    pub absolute_sum: u64,
    pub max_rgba: [u8; 4],
    pub peak_at: (usize, usize),
    pub peak_cpu: [u8; 4],
    pub peak_gpu: [u8; 4],
    pub over_16: usize,
    pub outside_neighborhood: usize,
}

impl PictureDifference {
    pub fn measure(cpu: &[u8], gpu: &[u8], width: usize) -> Self {
        assert_eq!(cpu.len(), gpu.len());
        assert!(width > 0 && !cpu.is_empty() && cpu.len() % (width * 4) == 0);
        let mut result = Self::default();
        let mut peak = 0;
        if cpu == gpu {
            return result;
        }
        for (i, (a, b)) in cpu.chunks_exact(4).zip(gpu.chunks_exact(4)).enumerate() {
            if a == b {
                continue;
            }
            let (x, y) = (i % width, i / width);
            result.changed += 1;
            let mut largest = 0;
            for c in 0..4 {
                let delta = a[c].abs_diff(b[c]);
                result.max_rgba[c] = result.max_rgba[c].max(delta);
                result.absolute_sum += u64::from(delta);
                largest = largest.max(delta);
            }
            if largest > peak {
                peak = largest;
                result.peak_at = (x, y);
                result.peak_cpu.copy_from_slice(a);
                result.peak_gpu.copy_from_slice(b);
            }
            if largest > 16 {
                result.over_16 += 1;
                // Triage only. A difference in a flat interior is worth
                // investigating separately from edge coverage.
                if outside(a, gpu, x, y, width) || outside(b, cpu, x, y, width) {
                    result.outside_neighborhood += 1;
                }
            }
        }
        result
    }
}

// Does any channel lie more than 16 levels beyond the other picture's
// local range? Clip at the edges so the test cannot wrap into another row.
fn outside(pixel: &[u8], other: &[u8], x: usize, y: usize, width: usize) -> bool {
    let height = other.len() / 4 / width;
    let mut low = [255u8; 4];
    let mut high = [0u8; 4];
    for row in y.saturating_sub(1)..=(y + 1).min(height - 1) {
        for col in x.saturating_sub(1)..=(x + 1).min(width - 1) {
            let start = 4 * (row * width + col);
            for c in 0..4 {
                low[c] = low[c].min(other[start + c]);
                high[c] = high[c].max(other[start + c]);
            }
        }
    }
    (0..4).any(|c| pixel[c].abs_diff(pixel[c].clamp(low[c], high[c])) > 16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_level_counts_and_row_edges_do_not_wrap() {
        let mut cpu = vec![255; 6 * 4];
        cpu[8] = 0;
        let mut gpu = cpu.clone();
        gpu[3] = 254;
        gpu[12] = 0;
        let d = PictureDifference::measure(&cpu, &gpu, 3);
        assert_eq!(d.changed, 2);
        assert_eq!(d.max_rgba, [255, 0, 0, 1]);
        assert_eq!(d.absolute_sum, 256);
        assert_eq!(d.peak_at, (0, 1));
        assert_eq!(d.over_16, 1);
        assert_eq!(d.outside_neighborhood, 1);
        assert_eq!(
            PictureDifference::measure(&gpu, &cpu, 3).outside_neighborhood,
            1
        );
        cpu[4] = 0;
        gpu[4] = 0;
        assert_eq!(
            PictureDifference::measure(&cpu, &gpu, 3).outside_neighborhood,
            0
        );
        assert_eq!(PictureDifference::measure(&cpu, &cpu, 3).changed, 0);
    }
}
