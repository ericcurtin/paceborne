// SPDX-License-Identifier: Apache-2.0
import Foundation
import WatchConnectivity
import WatchKit

/// What the watch can ask the phone for. The numbers are those of `Wish` in `crates/device/src/wrist.rs`.
enum Wish: UInt8 {
    case hello, start, pause, resume, lap, finish, show
}

/// Talks to the app on the iPhone. A message is the short number of a characteristic and its bytes,
/// as a sensor would send them.
final class Phone: NSObject, ObservableObject, WCSessionDelegate {
    @Published private(set) var now = Now()
    /// A line that shows for a few seconds.
    @Published private(set) var message = ""
    private let heart = Heart()
    @Published private(set) var beat = 0

    static var uptime: Double { ProcessInfo.processInfo.systemUptime }

    func begin() {
        heart.changed = { [weak self] bpm in self?.beat(bpm) }
        #if targetEnvironment(simulator)
        if let sample = ProcessInfo.processInfo.environment["PACEBORNE_SAMPLE"] {
            now.take(sample.replacingOccurrences(of: "|", with: "\n"), Self.uptime)
            beat = 142
            return
        }
        #endif
        guard WCSession.isSupported() else { return }
        WCSession.default.delegate = self
        WCSession.default.activate()
    }

    /// The page is in front, or a second has gone by.
    func look(open: Bool) {
        if now.isAway(Self.uptime) && !now.phase.isEmpty && !now.isOn { now.gone() }
        if now.isOn && now.isLost(Self.uptime) { now.gone() }
        // The workout keeps the app alive with a dark screen, so it runs only when there is something to do.
        heart.want(now.isOn || open && now.phase == "ready")
    }

    func wish(_ wish: Wish) { send(0xFA52, [wish.rawValue]) }

    private func beat(_ bpm: Int) {
        beat = bpm
        // The flags of the standard service: contact is known, and whether it is there.
        send(0x2A37, bpm > 0 ? [6, UInt8(clamping: bpm)] : [4, 0])
    }

    private func send(_ number: UInt16, _ bytes: [UInt8]) {
        guard WCSession.default.activationState == .activated else { return }
        let data = Data([UInt8(number >> 8), UInt8(number & 255)] + bytes)
        WCSession.default.sendMessageData(data, replyHandler: nil) { _ in }
    }

    func session(_: WCSession, activationDidCompleteWith state: WCSessionActivationState, error _: Error?) {
        if state == .activated { wish(.hello) }
    }

    func sessionReachabilityDidChange(_ session: WCSession) {
        if session.isReachable { wish(.hello) }
    }

    func session(_: WCSession, didReceiveMessageData data: Data) {
        guard let text = String(data: data, encoding: .utf8) else { return }
        DispatchQueue.main.async { self.told(text) }
    }

    private func told(_ text: String) {
        guard text.hasPrefix("!") else { return now.take(text, Self.uptime) }
        let lines = text.components(separatedBy: "\n")
        buzz(lines[0])
        guard lines.count > 1 else { return }
        message = lines[1]
        DispatchQueue.main.asyncAfter(deadline: .now() + 6) { [weak self] in
            if self?.message == lines[1] { self?.message = "" }
        }
    }

    private func buzz(_ kind: String) {
        switch kind {
        case "!alarm": WKInterfaceDevice.current().play(.failure)
        case "!long": WKInterfaceDevice.current().play(.notification)
        default: WKInterfaceDevice.current().play(.click)
        }
    }
}
