import Foundation
import LoricaPreferences
import XCTest

final class PreferencesTests: XCTestCase {
    func testOlderProfilesAndHostOverrides() throws {
        var prefs = try JSONDecoder().decode(ContentBlockingPreferences.self, from: Data("{}".utf8))
        XCTAssertEqual(prefs, ContentBlockingPreferences())
        prefs.setProtection(false, for: "example.org")
        XCTAssertEqual(prefs.engineExceptions, ["example.org": 3])
        prefs.setProtection(true, for: "example.org")
        XCTAssertTrue(prefs.exceptions.isEmpty)
        XCTAssertEqual(SiteBlockingException.normalizedHost("https://Example.org./"), "example.org")
    }

    func testCleanLinkPreservesSensitiveAndAmbiguousAddresses() throws {
        let prefix = "https://example.org/?utm_source=a&"
        for query in ["signature=1", "X-Amz-Date=1", "a_token=x", "c%6fde=y", "a=1;b=2"] {
            let url = try XCTUnwrap(URL(string: prefix + query))
            XCTAssertEqual(PageLink.clean(url), url.absoluteString)
        }
        let link = try XCTUnwrap(URL(string: prefix + "a=x%2Fy#part"))
        XCTAssertEqual(PageLink.clean(link), "https://example.org/?a=x%2Fy#part")
    }
}
