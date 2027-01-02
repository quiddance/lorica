import Foundation

extension ContentBlockingPreferences {
    public struct Packs: Encodable, Equatable {
        public let germany: Bool
        public let italy: Bool
        public let china: Bool?
        public let dutch: Bool?
        public let portuguese: Bool?
        public let spanish: Bool?
        public let cookie: Bool
        public let suggested: String?

        public init?(_ data: [String: NSNumber], prefs: ContentBlockingPreferences) {
            guard data["supportsPacks"]?.boolValue == true else { return nil }
            germany = prefs.germany
            italy = prefs.italy
            china = data["china"] == nil ? nil : prefs.china
            dutch = data["dutch"] == nil ? nil : prefs.dutch
            portuguese = data["portuguese"] == nil ? nil : prefs.portuguese
            spanish = data["spanish"] == nil ? nil : prefs.spanish
            cookie = prefs.cookieBanners
            switch data["suggested"]?.intValue {
            case 1: suggested = "germany"
            case 8: suggested = "italy"
            case 16 where china != nil: suggested = "china"
            case 32 where dutch != nil: suggested = "dutch"
            case 64 where portuguese != nil: suggested = "portuguese"
            case 128 where spanish != nil: suggested = "spanish"
            default: suggested = nil
            }
        }
    }

    @available(macOS 12, iOS 15, *)
    public struct Lists: Encodable, Equatable {
        public let summary: String
        public let details: String
        public let canUpdate: Bool

        public init(_ data: [String: NSNumber], packs: Packs? = nil,
                    automaticOff: String = "Automatic downloads are off.") {
            let revision = data["revision"]?.uint64Value ?? 0
            let checking = data["checking"]?.boolValue == true
            let ready = data["ready"]?.boolValue == true
            let automatic = data["automatic"]?.boolValue == true
            let failed = data["failed"]?.boolValue == true
            let active = revision == 0 ? "Packaged" : "Verified"
            var names = ["EasyList", "EasyPrivacy"]
            if revision != 0, let mask = data["extraLists"]?.uint64Value {
                if mask & 1 != 0 { names.append("EasyList Germany") }
                if mask & 2 != 0 { names.append("EasyList Cookie") }
                if mask & 4 != 0 { names.append("Fanboy’s Annoyance") }
            }
            var lines = [
                names.joined(separator: ", ") + " · " + active
                    + (revision == 0 ? "" : " · Revision \(revision)")
            ]
            var missing = false
            if let packs {
                for (name, key, selected) in [
                    ("EasyList Germany", "germany", packs.germany),
                    ("EasyList Italy", "italy", packs.italy),
                    ("EasyList China", "china", packs.china == true),
                    ("EasyList Dutch", "dutch", packs.dutch == true),
                    ("EasyList Portuguese", "portuguese", packs.portuguese == true),
                    ("EasyList Spanish", "spanish", packs.spanish == true),
                    ("EasyList Cookie", "cookie", packs.cookie),
                ] where selected {
                    let version = data[key]?.uint64Value ?? 0
                    if version > 0 {
                        names.append(name)
                        lines.append("\(name) · Revision \(version)")
                    } else {
                        missing = true
                        lines.append("\(name) · Awaiting download")
                    }
                }
            }
            let state = failed ? "Check failed" : missing ? "Download pending" : active
            summary = checking ? "Updating lists…" : "\(names.count) lists · \(state)"
            canUpdate = ready && !checking
            if !checking && failed {
                lines.append("Check failed. The current rules remain active.")
            }
            lines.append("")
            if let date = Self.date(data["lastSuccess"]) { lines.append("Last checked \(date)") }
            if !ready {
                lines.append("Update service unavailable.")
            } else if !automatic {
                lines.append(automaticOff)
                if missing && !checking { lines.append("Choose Update now to download selected lists.") }
            } else if let date = Self.date(data["nextAttempt"]) {
                lines.append("Next check \(date)")
            }
            lines.append("Powered by Brave’s adblock-rust.")
            details = lines.joined(separator: "\n")
        }

        private static func date(_ seconds: NSNumber?) -> String? {
            guard let time = seconds?.doubleValue, time > 0 else { return nil }
            return Date(timeIntervalSince1970: time).formatted(date: .abbreviated, time: .shortened)
        }
    }
}
