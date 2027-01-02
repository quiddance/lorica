use lorica_sdk::signals::*;

const ON: Signals = Signals { enabled: true };
const OFF: Signals = Signals { enabled: false };

#[test]
fn names_cannot_escape_the_baseline() {
    for name in ["Arial", "times NEW roman", "APPLE COLOR EMOJI"] {
        assert!(ON.font(name, false));
    }
    for name in [
        "",
        "Arial\0custom",
        "Arial Black Extra",
        "Ａrial",
        "Private Typeface",
        "Arial ",
    ] {
        assert!(OFF.font(name, false));
        assert!(!ON.font(name, false));
        assert!(ON.font(name, true));
        // SAFETY: name is a live, immutable input throughout the lookup.
        assert!(!unsafe { lorica_signal_font(true, false, name.as_ptr(), name.len()) });
    }
}

#[test]
fn language_keeps_the_primary_script_and_region() {
    for (native, expected) in [
        ("zh-Hant-TW,zh,en-US", "zh-Hant-TW"),
        ("ar-EG,fr", "ar-EG"),
        ("de-CH", "de-CH"),
        (" , he-IL , en", "he-IL"),
        ("", ""),
        (" , ", ""),
    ] {
        assert_eq!(ON.languages(native), expected);
        assert_eq!(OFF.languages(native), native);
        assert_eq!(ON.languages(expected), expected);
        for mode in [ON, OFF] {
            // SAFETY: input is owned by the fixture for the whole call.
            let range =
                unsafe { lorica_signal_languages(mode.enabled, native.as_ptr(), native.len()) };
            assert_eq!(
                &native[range.start..range.start + range.length],
                mode.languages(native)
            );
        }
    }
}

#[test]
fn related_hardware_exposures_stay_bounded() {
    for native in 1..=512 {
        let n = lorica_signal_processors(true, native);
        assert!(matches!(n, 1 | 2 | 4 | 8));
        assert!(n <= native);
        assert_eq!(ON.processors(n), n);
        assert_eq!(OFF.processors(native), native);
    }
    for gb in [0.5, 1., 2., 4., 8., 16., 32.] {
        assert_eq!(lorica_signal_memory(true, gb), gb.min(8.));
        assert_eq!(lorica_signal_memory(false, gb), gb);
    }
    for protected in [false, true] {
        for detailed in [false, true] {
            let disclosure = lorica_signal_display(protected, detailed, false);
            assert_eq!(disclosure.hide_work_area, protected && !detailed);
            assert_eq!(
                disclosure.color_bits,
                if protected && !detailed { 8 } else { 0 }
            );
            assert_eq!(
                lorica_signal_display(protected, detailed, true).color_bits,
                0
            );
        }
    }
}

#[test]
fn no_cached_permission_or_voice_inventory() {
    // Each tuple models the browser's fresh decision and selected sink.
    for (granted, selected, exposed) in [
        (false, false, false),
        (true, false, true),
        (false, false, false),
        (false, true, true),
        (false, false, false),
    ] {
        assert_eq!(lorica_signal_device(true, granted, selected), exposed);
        assert!(OFF.device(granted, selected));
    }
    assert!(ON.voice(true));
    assert!(!ON.voice(false));
    assert!(OFF.voice(false));
}
