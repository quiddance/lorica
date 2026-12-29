//! Reviewed local replacements. Only this module supplies CSS. Neither a
//! downloaded declaration nor an arbitrary selector is a repair request.
use super::Frame;

pub(super) const SCROLL_V1: &str = "cookie-scroll-v1";

// The document must contain a matching, non-dismissed notice. Avoid overriding
// the site's locks for another dialog. These selectors follow DOM changes
// automatically, including removal, dismissal and late attachment.
const ACTIVE: &str = r#":not(dialog:not([open]),[hidden],[inert],[aria-hidden="true"],[style*="display:none" i],[style*="display: none" i],:is([hidden],[inert],[aria-hidden="true"],[style*="display:none" i],[style*="display: none" i],dialog:not([open])) *)"#;
pub(super) const MAX_BYTES: usize = 16 * 1024;

// CSS attribute matching cannot parse arbitrary declarations. Accept only
// reviewed single-value forms, with property and value boundaries. Avoid
// inferring a vertical lock from text-overflow or overflow: hidden scroll.
fn inline(properties: &[&str], values: &[&str]) -> String {
    let mut selectors = Vec::new();
    for name in properties {
        for value in values {
            for space in ["", " "] {
                let pair = format!("{name}:{space}{value}");
                for (prefix, contains, ends) in
                    [("", "^=", "="), (";", "*=", "$="), ("; ", "*=", "$=")]
                {
                    selectors.push(format!(r#"[style{ends}"{prefix}{pair}" i]"#));
                    for end in [";", "!", " !"] {
                        selectors.push(format!(r#"[style{contains}"{prefix}{pair}{end}" i]"#));
                    }
                }
            }
        }
    }
    selectors.join(",")
}

static LOCK: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    format!(
        ":is({},.ot-overflow-hidden,.no-scroll,.noscroll,.noScroll,.scroll-lock,.scroll-locked,.disable-scroll,.modal-open,.cookie-modal-open,.didomi-popup-open)",
        inline(&["overflow", "overflow-y"], &["hidden", "clip"])
    )
});
static FIXED: std::sync::LazyLock<String> =
    std::sync::LazyLock::new(|| format!(":is({})", inline(&["position"], &["fixed"])));

// Each entry is a literal from the built-in catalog, never remote text.
// The caller intersects it with eligible, actually emitted cookie rules.
pub(super) fn replacement(
    id: &str,
    kind: &str,
    frame: Frame<'_>,
    eligible: impl Fn(&str) -> bool,
) -> Option<String> {
    if id != SCROLL_V1 || kind != "stylesheet" || !matches!(frame, Frame::TopLevel) {
        return None;
    }
    let notices = super::sheet::NOTICE_PRIORITY
        .iter()
        .copied()
        .filter(|name| eligible(name))
        .collect::<Vec<_>>()
        .join(",");
    if notices.is_empty() {
        return None;
    }
    let scope = format!(
        r#"html:has(:is({notices}){ACTIVE}):not(:has(:modal, :is(dialog[open],[role="dialog"],[role="alertdialog"],[aria-modal="true"]){ACTIVE}:not(:is({notices}),:is({notices}) *)))"#
    );
    // Only vertical overflow is repaired. Never rewrite inline styles or
    // affect horizontal scrolling, focus, consent state or nested scrollers.
    Some(format!(
        "/*{SCROLL_V1}*/\n:is({scope},{scope} > body){lock}{{overflow-y:auto!important}}\n{scope} > body{fixed}{{position:static!important;overflow-y:visible!important}}\n",
        lock = LOCK.as_str(),
        fixed = FIXED.as_str()
    ))
}

#[test]
fn replacement_requires_known_id_type_scope_and_permission() {
    for (id, kind, frame, granted) in [
        ("unknown", "stylesheet", Frame::TopLevel, true),
        (SCROLL_V1, "script", Frame::TopLevel, true),
        (
            SCROLL_V1,
            "stylesheet",
            Frame::SameOriginChild {
                top_level_url: "https://news.test/",
            },
            true,
        ),
        (SCROLL_V1, "stylesheet", Frame::Excluded, true),
        (SCROLL_V1, "stylesheet", Frame::TopLevel, false),
    ] {
        assert!(replacement(id, kind, frame, |_| granted).is_none());
    }
    let sheet = replacement(SCROLL_V1, "stylesheet", Frame::TopLevel, |_| true).unwrap();
    assert!(sheet.len() < MAX_BYTES && !sheet.contains("url(") && !sheet.contains("@import"));
}
