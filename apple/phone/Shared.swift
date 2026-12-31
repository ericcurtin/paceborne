// SPDX-License-Identifier: Apache-2.0
import ActivityKit
import Foundation

/// The recording on the lock screen. The app and the widgets know it by this name.
struct RunAttributes: ActivityAttributes {
    struct ContentState: Codable, Hashable {
        var title: String
        var text: String
        var seconds: Int
        /// The clock goes on by itself from here, or stands when it is nil.
        var since: Date?
    }
}

/// The numbers for the widgets, which the app writes and the widgets read.
func glanceFile() -> URL? {
    #if targetEnvironment(simulator)
    return URL(fileURLWithPath: "/tmp/paceborne-glance.json")
    #else
    // Whoever signs the app for a phone of their own gets another group, and it stands here.
    let own = (Bundle.main.infoDictionary?["ALTAppGroups"] as? [String])?.first
    let group = own ?? "group.io.github.ericcurtin.paceborne"
    return FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group)?.appendingPathComponent("glance.json")
    #endif
}
