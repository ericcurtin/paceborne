// SPDX-License-Identifier: Apache-2.0
import ActivityKit
import SwiftUI
import WidgetKit

@main
struct Widgets: WidgetBundle {
    var body: some Widget {
        TodayWidget()
        StartWidget()
        RunLive()
    }
}

// MARK: Looks

private func color(_ light: UInt32, _ dark: UInt32) -> Color {
    Color(UIColor { look in
        let rgb = look.userInterfaceStyle == .dark ? dark : light
        let part = { (shift: UInt32) in CGFloat(rgb >> shift & 0xFF) / 255 }
        return UIColor(red: part(16), green: part(8), blue: part(0), alpha: 1)
    })
}

// The same as in crates/app/assets/app.css.
private let card = color(0xFFFFFF, 0x171D24)
private let sunk = color(0xECEAE5, 0x1F262F)
private let ink = color(0x171C23, 0xEEF1F4)
private let soft = color(0x545C66, 0xA9B2BC)
private let lamp = color(0xF2A33A, 0xF5AD4B)
private let lampInk = color(0x2A1A02, 0x241602)

private func link(_ screen: String) -> URL { URL(string: "paceborne://open/\(screen)") ?? URL(string: "paceborne://open/today")! }

private extension View {
    /// Newer systems draw the ground themselves and set the edge.
    @ViewBuilder func ground() -> some View {
        if #available(iOS 17.0, *) {
            containerBackground(for: .widget) { card }
        } else {
            padding().frame(maxWidth: .infinity, maxHeight: .infinity).background(card)
        }
    }

    @ViewBuilder func noGround() -> some View {
        if #available(iOS 17.0, *) { containerBackground(for: .widget) { Color.clear } } else { self }
    }
}

// MARK: Today

/// The part of glance.json that is shown. See crates/app/src/glance.rs.
struct Glance: Decodable {
    struct Next: Decodable {
        var title: String
        var text: String
        var open: String
    }

    var day: String
    var steps: String?
    var steps_part: Int
    var sleep: String?
    var readiness: String?
    var water: String?
    var week: String
    var week_part: Int
    var session: Next?
    var mission: Next?
    var sport: String
    var locked: Bool

    static let example = Glance(
        day: "", steps: "6,420", steps_part: 80, sleep: "7:25 h", readiness: "78", water: "1.2 l", week: String(localized: "96 of 150 min"),
        week_part: 64, session: Next(title: String(localized: "Easy run"), text: String(localized: "Today, 40 min"), open: "start"), sport: "Run", locked: false
    )

    /// The numbers of another day are not shown as those of today.
    static func read(_ now: Date) -> Glance? {
        guard let file = glanceFile(), let data = try? Data(contentsOf: file) else { return nil }
        let parts = Calendar(identifier: .gregorian).dateComponents([.year, .month, .day], from: now)
        let today = String(format: "%04d-%02d-%02d", parts.year ?? 0, parts.month ?? 0, parts.day ?? 0)
        guard let glance = try? JSONDecoder().decode(Glance.self, from: data), glance.day == today else { return nil }
        return glance.locked ? nil : glance
    }
}

struct Moment: TimelineEntry {
    let date: Date
    let glance: Glance?
}

struct Moments: TimelineProvider {
    func placeholder(in context: Context) -> Moment { Moment(date: .now, glance: .example) }

    func getSnapshot(in context: Context, completion: @escaping (Moment) -> Void) {
        completion(Moment(date: .now, glance: context.isPreview ? .example : Glance.read(.now)))
    }

    func getTimeline(in context: Context, completion: @escaping (Timeline<Moment>) -> Void) {
        let now = Date()
        let midnight = Calendar.current.nextDate(after: now, matching: DateComponents(hour: 0), matchingPolicy: .nextTime)
        let tomorrow = midnight ?? now.addingTimeInterval(86400)
        completion(Timeline(entries: [Moment(date: now, glance: .read(now)), Moment(date: tomorrow, glance: nil)], policy: .never))
    }
}

struct TodayWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "today", provider: Moments()) { TodayView(glance: $0.glance) }
            .configurationDisplayName("Today")
            .description("Steps, sleep, readiness, water, the week goal and what comes next.")
            .supportedFamilies([.systemSmall, .systemMedium, .accessoryCircular, .accessoryRectangular, .accessoryInline])
    }
}

private struct TodayView: View {
    @Environment(\.widgetFamily) private var family
    let glance: Glance?

    private var next: Glance.Next { glance?.session ?? glance?.mission ?? .init(title: String(localized: "Start a recording"), text: glance?.sport ?? "Paceborne", open: "start") }
    private var steps: String { glance?.steps ?? "–" }
    private var stepsPart: Double { Double(glance?.steps_part ?? 0) / 100 }
    private var week: String { glance.map { String(localized: "Week: \($0.week)") } ?? String(localized: "No values yet") }
    private var weekPart: Double { Double(glance?.week_part ?? 0) / 100 }

    var body: some View {
        switch family {
        case .accessoryCircular:
            Gauge(value: stepsPart) { Text("Steps") } currentValueLabel: { Image(systemName: "shoeprints.fill") }
                .gaugeStyle(.accessoryCircularCapacity)
                .accessibilityLabel("Steps: \(steps)")
                .widgetURL(link("health"))
                .noGround()
        case .accessoryRectangular:
            VStack(alignment: .leading, spacing: 2) {
                Text("\(steps) steps").font(.headline)
                Text(week).font(.caption)
                ProgressView(value: weekPart)
            }
            .widgetURL(link("today"))
            .noGround()
        case .accessoryInline:
            Text("\(steps) steps").widgetURL(link("health")).noGround()
        case .systemSmall:
            VStack(alignment: .leading, spacing: 8) {
                one("Steps", glance?.steps, large: true)
                ProgressView(value: stepsPart).tint(lamp)
                Spacer(minLength: 0)
                Text(week).font(.caption).foregroundColor(soft)
                ProgressView(value: weekPart).tint(lamp)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .widgetURL(link("today"))
            .ground()
        default:
            VStack(alignment: .leading, spacing: 8) {
                HStack(alignment: .top) {
                    Link(destination: link("health")) { one("Steps", glance?.steps) }
                    Link(destination: link("sleep")) { one("Sleep", glance?.sleep) }
                    Link(destination: link("health")) { one("Readiness", glance?.readiness) }
                    Link(destination: link("daily:water")) { one("Water", glance?.water) }
                }
                Link(destination: link("today")) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text(week).font(.caption).foregroundColor(soft)
                        ProgressView(value: weekPart).tint(lamp)
                    }
                }
                Spacer(minLength: 0)
                Link(destination: link(next.open)) {
                    HStack {
                        VStack(alignment: .leading, spacing: 1) {
                            Text(next.title).font(.subheadline.weight(.semibold)).foregroundColor(ink).lineLimit(1)
                            Text(next.text).font(.caption).foregroundColor(soft).lineLimit(1)
                        }
                        Spacer()
                        Image(systemName: "play.fill").foregroundColor(lampInk).frame(width: 36, height: 36).background(Circle().fill(lamp))
                    }
                }
            }
            .ground()
        }
    }

    private func one(_ name: LocalizedStringKey, _ value: String?, large: Bool = false) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(name).font(.caption).foregroundColor(soft)
            Text(value ?? "–").font(large ? .title.weight(.semibold) : .headline).monospacedDigit().foregroundColor(ink)
        }
        .lineLimit(1)
        .minimumScaleFactor(0.7)
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(name) + Text(verbatim: ": " + (value ?? String(localized: "no value yet"))))
    }
}

// MARK: Start and log

struct StartWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "start", provider: Moments()) { _ in StartView() }
            .configurationDisplayName("Start and log")
            .description("Start a recording or the next mission, and write down water or weight.")
            .supportedFamilies([.systemSmall, .systemMedium])
    }
}

private struct StartView: View {
    @Environment(\.widgetFamily) private var family

    var body: some View {
        if family == .systemSmall {
            one("Start", "play.fill", first: true).widgetURL(link("start")).ground()
        } else {
            HStack(spacing: 8) {
                Link(destination: link("start")) { one("Start", "play.fill", first: true) }
                Link(destination: link("story")) { one("Mission", "headphones") }
                Link(destination: link("daily:water")) { one("Water", "drop.fill") }
                Link(destination: link("daily:weight")) { one("Weight", "scalemass.fill") }
            }
            .ground()
        }
    }

    private func one(_ name: LocalizedStringKey, _ symbol: String, first: Bool = false) -> some View {
        VStack(spacing: 6) {
            Image(systemName: symbol).font(.title2)
            Text(name).font(.caption.weight(.semibold)).lineLimit(1).minimumScaleFactor(0.7)
        }
        .foregroundColor(first ? lampInk : ink)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(RoundedRectangle(cornerRadius: 16).fill(first ? lamp : sunk))
    }
}

// MARK: The recording

private struct Clock: View {
    let run: RunAttributes.ContentState

    var body: some View {
        if let since = run.since {
            Text(timerInterval: since...Date.distantFuture, countsDown: false)
        } else {
            let (h, m, s) = (run.seconds / 3600, run.seconds / 60 % 60, run.seconds % 60)
            Text(h > 0 ? String(format: "%d:%02d:%02d", h, m, s) : String(format: "%d:%02d", m, s))
        }
    }
}

struct RunLive: Widget {
    var body: some WidgetConfiguration {
        ActivityConfiguration(for: RunAttributes.self) { context in
            VStack(alignment: .leading, spacing: 2) {
                HStack(alignment: .firstTextBaseline) {
                    title(context.state).foregroundColor(ink)
                    Spacer()
                    Clock(run: context.state)
                        .font(.system(size: 34, weight: .semibold, design: .rounded))
                        .monospacedDigit()
                        .multilineTextAlignment(.trailing)
                        .foregroundColor(ink)
                        .opacity(context.isStale ? 0.4 : 1)
                }
                values(context.state, context.isStale).foregroundColor(soft)
            }
            .padding()
            .activityBackgroundTint(card)
            .activitySystemActionForegroundColor(ink)
            .widgetURL(link("live"))
        } dynamicIsland: { context in
            DynamicIsland {
                DynamicIslandExpandedRegion(.leading) { title(context.state).foregroundColor(.white).padding(.leading, 4) }
                DynamicIslandExpandedRegion(.trailing) {
                    Clock(run: context.state).font(.title.weight(.semibold)).monospacedDigit().multilineTextAlignment(.trailing).foregroundColor(.white)
                }
                DynamicIslandExpandedRegion(.bottom) {
                    values(context.state, context.isStale).foregroundColor(.white.opacity(0.7)).frame(maxWidth: .infinity, alignment: .leading).padding(.leading, 4)
                }
            } compactLeading: {
                symbol(context.state)
            } compactTrailing: {
                Clock(run: context.state).monospacedDigit().multilineTextAlignment(.trailing).foregroundColor(.white).frame(maxWidth: 56)
            } minimal: {
                symbol(context.state)
            }
            .widgetURL(link("live"))
            .keylineTint(lamp)
        }
    }

    private func symbol(_ run: RunAttributes.ContentState) -> some View {
        Image(systemName: run.since == nil ? "pause.fill" : "location.fill").foregroundColor(lamp)
    }

    private func title(_ run: RunAttributes.ContentState) -> some View {
        Text(run.title).font(.headline).lineLimit(1).minimumScaleFactor(0.8)
    }

    private func values(_ run: RunAttributes.ContentState, _ old: Bool) -> some View {
        Text(old ? String(localized: "Open Paceborne to go on") : run.text).font(.title3.weight(.medium)).monospacedDigit().lineLimit(1).minimumScaleFactor(0.7)
    }
}
