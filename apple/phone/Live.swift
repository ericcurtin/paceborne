// SPDX-License-Identifier: Apache-2.0
import ActivityKit
import Foundation
import WidgetKit

// The three calls that `crates/apple/src/outside.rs` makes, because Rust cannot reach these frameworks.

private let line = DispatchQueue(label: "paceborne.live")
private var last: Task<Void, Never>?
/// Somebody who has wiped it away does not want it back in the same recording.
private var begun = false

/// Goes to where the app writes its own errors. The same one is written once.
private func complain(_ text: String) {
    guard text != complaint else { return }
    complaint = text
    FileHandle.standardError.write(Data((text + "\n").utf8))
}

private var complaint = ""

/// One after the other, in the order of the calls.
private func next(_ work: @escaping () async -> Void) {
    line.async {
        let before = last
        last = Task {
            await before?.value
            await work()
        }
    }
}

/// `since` is in seconds since 1970, or 0 while the clock stands.
@_cdecl("paceborne_run")
public func run(_ title: UnsafePointer<CChar>, _ text: UnsafePointer<CChar>, _ seconds: Int64, _ since: Double) {
    let state = RunAttributes.ContentState(
        title: String(cString: title),
        text: String(cString: text),
        seconds: Int(seconds),
        since: since > 0 ? Date(timeIntervalSince1970: since) : nil
    )
    next {
        // Two minutes without news means that the app was closed by force.
        let content = ActivityContent(state: state, staleDate: Date().addingTimeInterval(120))
        if begun {
            for activity in Activity<RunAttributes>.activities { await activity.update(content) }
        } else if ActivityAuthorizationInfo().areActivitiesEnabled {
            do {
                _ = try Activity.request(attributes: RunAttributes(), content: content)
                begun = true
            } catch {
                complain("The lock screen did not take the recording: \(error)")
            }
        } else {
            complain("The lock screen is switched off for this app.")
        }
    }
}

@_cdecl("paceborne_run_end")
public func runEnd() {
    next {
        begun = false
        for activity in Activity<RunAttributes>.activities { await activity.end(nil, dismissalPolicy: .immediate) }
    }
}

@_cdecl("paceborne_glance")
public func glance(_ json: UnsafePointer<CChar>) {
    let data = Data(String(cString: json).utf8)
    guard let file = glanceFile(), (try? data.write(to: file, options: .atomic)) != nil else { return }
    WidgetCenter.shared.reloadAllTimelines()
}
