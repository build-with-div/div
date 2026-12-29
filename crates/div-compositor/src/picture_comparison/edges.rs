//! Report edge locations separately from coverage. A pixel outside the
//! other image's local range cannot be explained by mixing those neighbours.

/// Print the peak channel's neighborhood and the extent of the differences.
pub fn report(cpu: &[u8], gpu: &[u8], width: usize) {
    assert_eq!(cpu.len(), gpu.len());
    assert!(width > 0 && !cpu.is_empty() && cpu.len() % (width * 4) == 0);
    let height = cpu.len() / 4 / width;
    let mut largest = (0, 0, 0, 0);
    let mut bounds = [width, height, 0, 0];
    let mut hard = 0;
    let mut outside = [0; 2];
    let mut by_x = vec![0; width];
    let mut by_y = vec![0; height];
    for (i, (a, b)) in cpu.chunks_exact(4).zip(gpu.chunks_exact(4)).enumerate() {
        if a == b {
            continue;
        }
        let (x, y) = (i % width, i / width);
        bounds = [
            bounds[0].min(x),
            bounds[1].min(y),
            bounds[2].max(x),
            bounds[3].max(y),
        ];
        by_x[x] += 1;
        by_y[y] += 1;
        let mut missed = [false; 2];
        for channel in 0..3 {
            let diff = a[channel].abs_diff(b[channel]);
            if diff > largest.0 {
                largest = (diff, x, y, channel);
            }
            for (j, (value, other)) in [(a[channel], gpu), (b[channel], cpu)]
                .into_iter()
                .enumerate()
            {
                let (mut min, mut max) = (255, 0);
                for row in y.saturating_sub(1)..=(y + 1).min(height - 1) {
                    for col in x.saturating_sub(1)..=(x + 1).min(width - 1) {
                        let v = other[(row * width + col) * 4 + channel];
                        min = min.min(v);
                        max = max.max(v);
                    }
                }
                missed[j] |= value < min || value > max;
            }
        }
        hard += usize::from(a.iter().chain(b).all(|v| *v == 0 || *v == 255));
        for j in 0..2 {
            outside[j] += usize::from(missed[j]);
        }
    }
    let (peak, x, y, c) = largest;
    if peak == 0 {
        return;
    }
    let dominant = |counts: &[i32]| counts.iter().copied().enumerate().max_by_key(|&(_, n)| n);
    eprintln!("edge bounds={bounds:?} outside 3x3={outside:?} binary flips={hard} busiest column={:?} row={:?} peak={peak} at ({x},{y}) channel {c}", dominant(&by_x), dominant(&by_y));
    let left = x.saturating_sub(4);
    for row in y.saturating_sub(3)..=(y + 3).min(height - 1) {
        let crop = |src: &[u8]| {
            (left..=(x + 4).min(width - 1))
                .map(|col| src[4 * (width * row + col) + c])
                .collect::<Vec<_>>()
        };
        eprintln!(
            "crop x={left} y={row} CPU {:?} Vulkan {:?}",
            crop(cpu),
            crop(gpu)
        );
    }
}
