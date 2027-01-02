use lorica_sdk::{
    canvas::{CanvasPattern, Format},
    fingerprint::{BrowserSession, Context, Policy, Surface},
    media::*,
};

fn binding(session: &mut BrowserSession, site: &str, private: bool, surface: Surface) -> u64 {
    let policy = Policy {
        requested: true,
        site_exception: false,
        documents_and_frames: true,
        workers: true,
    };
    session
        .bind(
            policy,
            Context {
                partition: b"profile",
                top_origin: site,
                private,
            },
            surface,
        )
        .unwrap()
}

#[test]
fn scoped_audio_has_its_own_domain_and_expires() {
    let site = "https://shop.example.org/";
    let mut session = BrowserSession::new(false).unwrap();
    let mut private = BrowserSession::new(true).unwrap();
    let mut renewed = BrowserSession::new(false).unwrap();
    let id = binding(&mut session, site, false, Surface::Graphics);
    let sibling = binding(
        &mut session,
        "https://news.example.org/",
        false,
        Surface::Graphics,
    );
    let other = binding(
        &mut session,
        "https://news.example.net/",
        false,
        Surface::Graphics,
    );
    let incognito = binding(&mut private, site, true, Surface::Graphics);
    let reopen = binding(&mut renewed, site, false, Surface::Graphics);
    let canvas = binding(&mut session, site, false, Surface::Canvas);
    let audio = binding(&mut session, site, false, Surface::Audio);
    let choices = |owner: &BrowserSession, binding| unsafe { lorica_audio_choices(owner, binding) };
    let first = choices(&session, id);
    assert_ne!(first, 0);
    assert_eq!(first, choices(&session, sibling));
    assert_ne!(first, choices(&session, other));
    assert_ne!(first, choices(&private, incognito));
    assert_ne!(first, choices(&renewed, reopen));
    assert_ne!(first, session.canvas_pattern(id).unwrap().choices());
    assert_ne!(choices(&session, audio), 0);
    assert_eq!(choices(&session, canvas), 0);
    assert_eq!(choices(&private, id), 0);
    session.retire(id);
    assert_eq!(choices(&session, id), 0);
}

#[test]
fn metadata_and_pixel_layout() {
    for enabled in [true, false] {
        let policy = lorica_gpu_disclosure(enabled);
        assert_eq!(policy.debug_renderer, !enabled);
        assert_eq!(policy.adapter_identity, !enabled);
    }
    let pack = Pack {
        alignment: 8,
        row_length: 3,
        skip_rows: 1,
        skip_pixels: 1,
    };
    let pattern = CanvasPattern::from_choices(1).unwrap();
    let mut view = [77; 44];
    let mut pixels = [57, 103, 1, 255, 57, 103, 2, 255].repeat(2);
    view[20..28].copy_from_slice(&pixels[..8]);
    view[36..].copy_from_slice(&pixels[8..]);
    let mut expected = view;
    assert!(pattern.apply(&mut pixels, 2, 2, 8, Format::Rgba8));
    expected[20..28].copy_from_slice(&pixels[..8]);
    expected[36..].copy_from_slice(&pixels[8..]);
    assert_ne!(view, expected);
    let initial = view;
    for bad in [
        Pack {
            alignment: 3,
            ..pack
        },
        Pack {
            row_length: usize::MAX,
            ..pack
        },
        Pack {
            skip_rows: usize::MAX,
            ..pack
        },
        Pack {
            skip_pixels: 2,
            ..pack
        },
    ] {
        assert!(bad.read(pattern, &mut view, 2, 2).is_none());
    }
    assert!(pack.read(pattern, &mut view[..43], 2, 2).is_none());
    assert_eq!(view, initial);
    assert_eq!(lorica_webgl_layout(43, 2, 2, pack).bytes, 0);
    let layout = lorica_webgl_layout(44, 2, 2, pack);
    assert_eq!((layout.start, layout.stride, layout.bytes), (20, 16, 8));
    pack.read(pattern, &mut view, 2, 2).unwrap();
    assert_eq!(view, expected);
}

#[test]
fn stable_bounded_analysis_and_untouched_silence() {
    let mut special = [
        0.0,
        -0.0,
        1.0,
        -1.0,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::from_bits(1),
    ];
    let bits = special.map(f32::to_bits);
    let pattern = AudioPattern::from_choices(0x2859_33fc_4516_87a2).unwrap();
    pattern.floats(&mut special);
    assert_eq!(special.map(f32::to_bits), bits);
    let input: Vec<_> = (0..48000).map(|i| (i as f32 * 0.0576).sin()).collect();
    let mut output = input.clone();
    unsafe { lorica_audio_floats(0, output.as_mut_ptr(), output.len()) };
    assert_eq!(input, output);
    pattern.floats(&mut output);
    assert_ne!(input, output);
    for (a, b) in input.iter().zip(&output) {
        assert!((a - b).abs() <= a.abs() * 1.5e-6);
    }
    let mut overlap = input[79..304].to_vec();
    pattern.floats(&mut overlap);
    assert_eq!(overlap, output[79..304]);
    pattern.floats(&mut overlap);
    assert_eq!(overlap, output[79..304]);
    let original: Vec<_> = (0u8..=255).collect();
    let mut bytes = original.clone();
    unsafe { lorica_audio_bytes(0, bytes.as_mut_ptr(), bytes.len()) };
    assert_eq!(bytes, original);
    unsafe { lorica_audio_bytes(pattern.choices(), bytes.as_mut_ptr(), bytes.len()) };
    assert_ne!(bytes, original);
    assert!(
        bytes
            .iter()
            .zip(&original)
            .all(|(a, b)| a.abs_diff(*b) <= 1)
    );
    for i in [0, 128, 255] {
        assert_eq!(bytes[i], original[i]);
    }
    let once = bytes.clone();
    pattern.bytes(&mut bytes);
    assert_eq!(bytes, once);
}
