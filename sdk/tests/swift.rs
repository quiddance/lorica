#[test]
fn offline_link_binding_uses_the_core_catalog() {
    let swift = include_str!("../swift/PageLink.swift");
    let (_, tail) = swift
        .split_once("static let protectedParameters = \"\"\"")
        .unwrap();
    let (catalog, _) = tail.split_once("\"\"\"").unwrap();
    assert!(
        catalog
            .split_ascii_whitespace()
            .eq(lorica_sdk::lorica::navigation::PROTECTED.split_ascii_whitespace())
    );
}
