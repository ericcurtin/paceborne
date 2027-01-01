// SPDX-License-Identifier: Apache-2.0
import SwiftUI

@main
struct Watch: App {
    @StateObject private var phone = Phone()
    @Environment(\.scenePhase) private var scene

    var body: some Scene {
        WindowGroup {
            // The clock goes on every second, also between two messages of the phone.
            TimelineView(.periodic(from: .now, by: 1)) { moment in
                Page(phone: phone).onChange(of: moment.date) { _ in phone.look(open: scene == .active) }
            }
            .onAppear { phone.begin() }
        }
        .onChange(of: scene) { new in
            if new == .active { phone.wish(.hello) }
            phone.look(open: new == .active)
        }
    }
}

private let lamp = Color(red: 0.96, green: 0.68, blue: 0.29)
private let lampInk = Color(red: 0.14, green: 0.09, blue: 0.01)
private let ink = Color(red: 0.93, green: 0.95, blue: 0.96)
private let soft = Color(red: 0.66, green: 0.70, blue: 0.74)
private let sunk = Color(red: 0.12, green: 0.15, blue: 0.18)
private let rose = Color(red: 0.94, green: 0.44, blue: 0.55)

/// One page: what to do on the phone, or the recording with its buttons.
struct Page: View {
    @ObservedObject var phone: Phone

    var body: some View {
        let now = phone.now
        let away = now.isAway(Phone.uptime)
        ScrollView {
            VStack(spacing: 4) {
                if now.isOn {
                    over(line(now, away))
                    clock(now)
                    if !away {
                        ForEach(now.hints, id: \.self) { Text($0).font(.title3.weight(.medium)).foregroundColor(lamp) }
                    }
                    values(now)
                    buttons(now).disabled(away)
                } else if now.phase == "ready" {
                    over(phone.message.isEmpty ? String(localized: "Ready") : phone.message)
                    Text(now.title).foregroundColor(ink)
                    heart
                    button("Start", first: true) { phone.wish(.start) }
                } else if now.phase == "finished" {
                    over(String(localized: "Finished"))
                    clock(now)
                    values(now)
                } else {
                    over(String(localized: "Open Start in Paceborne on your iPhone. The first time, add this watch there as a heart-rate sensor."))
                }
            }
            .multilineTextAlignment(.center)
            .frame(maxWidth: .infinity)
        }
    }

    private func line(_ now: Now, _ away: Bool) -> String {
        if !phone.message.isEmpty { return phone.message }
        if away { return String(localized: "iPhone out of reach") }
        return now.phase == "paused" ? String(localized: "Paused") : now.title
    }

    private func over(_ text: String) -> some View { Text(text).font(.footnote).foregroundColor(soft) }

    private func clock(_ now: Now) -> some View {
        Text(now.clock(Phone.uptime)).font(.system(size: 38, weight: .medium, design: .rounded)).monospacedDigit().foregroundColor(ink)
    }

    @ViewBuilder private func values(_ now: Now) -> some View {
        ForEach(now.values, id: \.self) { Text($0).monospacedDigit().foregroundColor(ink) }
        heart
    }

    @ViewBuilder private var heart: some View {
        if phone.beat > 0 {
            Label("\(phone.beat) bpm", systemImage: "heart.fill").monospacedDigit().foregroundColor(rose)
        }
    }

    @ViewBuilder private func buttons(_ now: Now) -> some View {
        if now.phase == "paused" {
            button("Resume", first: true) { phone.wish(.resume) }
            button("Finish") { phone.wish(.finish) }
        } else {
            button("Pause", first: true) { phone.wish(.pause) }
            button("Lap") { phone.wish(.lap) }
        }
        if let shown = now.shown {
            button(shown ? "Stop showing my place" : "Show my place") { phone.wish(.show) }
        }
    }

    private func button(_ name: LocalizedStringKey, first: Bool = false, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(name).font(.body.weight(.medium)).frame(maxWidth: .infinity).foregroundColor(first ? lampInk : ink)
        }
        .buttonStyle(.borderedProminent)
        .tint(first ? lamp : sunk)
        .padding(.top, 2)
    }
}
