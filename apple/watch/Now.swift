// SPDX-License-Identifier: Apache-2.0
import Foundation

/// What the watch knows now. The phone sends it, one value to a line.
struct Now {
    /// Empty while no phone is there.
    private(set) var phase = ""
    private(set) var title = ""
    private(set) var values: [String] = []
    /// What matters most now: what is left of a step, the next turn, the gap in a race.
    private(set) var hints: [String] = []
    /// Whether others see where I am, or nil when it cannot be begun here.
    private(set) var shown: Bool?
    private var seconds = 0
    /// Seconds since the watch was started.
    private var heard = -1e9

    var isOn: Bool { ["running", "resting", "paused"].contains(phase) }

    /// The phone says something every few seconds.
    func isAway(_ now: Double) -> Bool { now - heard > 15 }

    /// Longer than a phone is likely to be out of reach.
    func isLost(_ now: Double) -> Bool { now - heard > 900 }

    /// The first line is the phase, then the seconds of motion, the title and the values.
    mutating func take(_ text: String, _ now: Double) {
        let lines = text.components(separatedBy: "\n")
        heard = now
        phase = lines[0]
        seconds = lines.count > 1 ? Int(lines[1]) ?? 0 : 0
        title = lines.count > 2 ? lines[2] : ""
        let rest = lines.dropFirst(3)
        shown = rest.first { $0.hasPrefix("@") }.map { $0 == "@on" }
        hints = rest.filter { $0.hasPrefix(">") }.map { String($0.dropFirst()) }
        values = rest.filter { !$0.hasPrefix("@") && !$0.hasPrefix(">") && !$0.isEmpty }
    }

    mutating func gone() { phase = "" }

    /// The clock goes on between two messages, and when the phone is out of reach for a while.
    func clock(_ now: Double) -> String {
        let s = seconds + (phase == "running" ? Int(now - heard) : 0)
        let two = { (n: Int) in n < 10 ? "0\(n)" : "\(n)" }
        return s >= 3600 ? "\(s / 3600):\(two(s / 60 % 60)):\(two(s % 60))" : "\(s / 60):\(two(s % 60))"
    }
}
