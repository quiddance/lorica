use lorica_sdk::canvas::{CanvasPattern, Format, lorica_canvas_read};

#[test]
fn crops_redraws_channel_orders_and_padding() {
    let pattern = CanvasPattern::from_choices(0xa158_dbfa_362a_82d5).unwrap();
    let mut image = Vec::new();
    for alpha in [255, 128, 0] {
        for v in 0..=255 {
            image.extend_from_slice(&[56, 95, v, alpha]);
        }
        image.extend_from_slice(&[19; 5]);
    }
    let original = image.clone();
    let stride = 1029;
    assert!(pattern.apply(&mut image, 256, 3, stride, Format::Rgba8));
    assert_ne!(image, original);
    for (output, raw) in image.chunks(stride).zip(original.chunks(stride)) {
        assert_eq!(output[1024..], raw[1024..]);
        for (p, q) in output.chunks_exact(4).zip(raw.chunks_exact(4)).take(256) {
            assert_eq!(p[3], q[3]);
            assert!(
                p.iter()
                    .zip(q)
                    .map(|(&a, &b)| a.abs_diff(b) as u16)
                    .sum::<u16>()
                    <= 1
            );
            if q[3] != 255 {
                assert_eq!(p, q);
            }
        }
        let mut crop = raw[84..680].to_vec();
        for p in crop.chunks_exact_mut(4) {
            p.swap(0, 2);
        }
        assert!(pattern.apply(&mut crop, 149, 1, 596, Format::Bgra8));
        for p in crop.chunks_exact_mut(4) {
            p.swap(0, 2);
        }
        assert_eq!(crop, output[84..680]);
    }
    let once = image.clone();
    assert!(pattern.apply(&mut image, 256, 3, stride, Format::Rgba8));
    assert_eq!(image, once);
}

#[test]
fn invalid_or_disabled_never_writes() {
    let mut image = [34; 16];
    for (bits, w, h, stride, fmt) in [
        (0, 2, 2, 8, 0),
        (1, 2, 2, 7, 0),
        (1, 2, 2, 9, 0),
        (1, 2, 2, 8, 2),
        (1, 2, 2, 16, 3),
        (1, 2, 2, 8, 255),
        (1, usize::MAX, 2, 8, 1),
        (1, 2, usize::MAX, usize::MAX, 0),
    ] {
        assert!(!unsafe {
            lorica_canvas_read(bits, image.as_mut_ptr(), image.len(), w, h, stride, fmt)
        });
        assert_eq!(image, [34; 16]);
    }
}

#[test]
fn half_float_endpoints_and_hdr() {
    let pattern = CanvasPattern::from_choices(1).unwrap();
    let mut values = [
        0x3800u16, 0x3800, 0x3400, 0x3c00, 0x4000, 0x3800, 0x3400, 0x3c00, 0x3800, 0x3800, 0x3400,
        0,
    ]
    .into_iter()
    .flat_map(u16::to_ne_bytes)
    .collect::<Vec<_>>();
    let previous = values.clone();
    assert!(pattern.apply(&mut values, 3, 1, 24, Format::RgbaF16));
    assert_ne!(values[4..6], previous[4..6]);
    assert_eq!(values[6..], previous[6..]);
    let once = values.clone();
    assert!(pattern.apply(&mut values, 3, 1, 24, Format::RgbaF16));
    assert_eq!(values, once);
}

#[test]
fn single_precision_matches_bytes_and_skips_invalid_or_translucent_colors() {
    let pattern = CanvasPattern::from_choices(0x6f5ab39dc1493be2).unwrap();
    let mut bytes: Vec<_> = (0..=255u8).flat_map(|b| [57, 103, b, 255]).collect();
    let mut floats: Vec<_> = bytes
        .iter()
        .flat_map(|v| (f32::from(*v) / 255.0).to_ne_bytes())
        .collect();
    assert!(pattern.apply(&mut bytes, 256, 1, 1024, Format::Rgba8));
    assert!(pattern.apply(&mut floats, 256, 1, 4096, Format::RgbaF32));
    for (sample, b) in floats.chunks_exact(4).zip(bytes) {
        assert_eq!(
            f32::from_ne_bytes(sample.try_into().unwrap()),
            f32::from(b) / 255.0
        );
    }
    for (color, alpha) in [
        (f32::NAN, 1.0f32),
        (-0.1, 1.0),
        (1.1, 1.0),
        (0.5, 0.8),
        (f32::INFINITY, 1.0),
    ] {
        let mut p: Vec<_> = [color, 0.25, 0.5, alpha]
            .into_iter()
            .flat_map(f32::to_ne_bytes)
            .collect();
        let raw = p.clone();
        assert!(pattern.apply(&mut p, 1, 1, 16, Format::RgbaF32));
        assert_eq!(raw, p);
    }
}
