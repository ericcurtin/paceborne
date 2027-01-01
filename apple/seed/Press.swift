// SPDX-License-Identifier: Apache-2.0
// Only for a simulator: touches the pages of Health and of the app as a person would, and takes pictures.
import XCTest

final class Press: XCTestCase {
    let id = "io.github.ericcurtin.paceborne"
    let out = URL(fileURLWithPath: ProcessInfo.processInfo.environment["OUT"] ?? NSTemporaryDirectory())
    lazy var app = XCUIApplication(bundleIdentifier: id)
    lazy var seed = XCUIApplication(bundleIdentifier: id + ".seed")
    let sheet = XCUIApplication(bundleIdentifier: "com.apple.HealthPrivacyService")
    let home = XCUIApplication(bundleIdentifier: "com.apple.springboard")

    func shot(_ name: String) {
        try? XCUIScreen.main.screenshot().pngRepresentation.write(to: out.appendingPathComponent(name + ".png"))
    }

    func say(_ line: String) {
        let file = out.appendingPathComponent("pressed.txt")
        let old = (try? String(contentsOf: file, encoding: .utf8)) ?? ""
        try? (old + line + "\n").write(to: file, atomically: true, encoding: .utf8)
    }

    /// Touches what begins with one of these names, in whatever app shows it. `last` takes the one furthest down.
    @discardableResult
    func touch(_ names: [String], in apps: [XCUIApplication], wait: Double = 20, last: Bool = false) -> Bool {
        let until = Date().addingTimeInterval(wait)
        repeat {
            for app in apps where app.state != .notRunning && app.state != .unknown {
                for name in names {
                    for rule in ["label == %@", "label BEGINSWITH %@"] {
                        let found = app.descendants(matching: .any).matching(NSPredicate(format: rule, name))
                        let all = found.allElementsBoundByIndex
                        for one in last ? all.sorted(by: { $0.frame.midY > $1.frame.midY }) : all where one.exists && one.frame.height > 0 && one.frame.height < 200 {
                            for _ in 0..<6 where one.frame.maxY > home.frame.height - 40 { app.swipeUp(velocity: .slow) }
                            say("TOUCH \(name): \(one.elementType.rawValue) \(one.label) \(one.frame)")
                            one.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5)).tap()
                            return true
                        }
                    }
                }
            }
            sleep(1)
        } while Date() < until
        say("NOT FOUND \(names)")
        for app in apps where app.state != .notRunning && app.state != .unknown { say(app.debugDescription) }
        return false
    }

    func allow(_ asker: XCUIApplication) {
        touch(["Turn On All", "Turn All On", "Turn All Categories On"], in: [asker, sheet, home])
        sleep(2)
        touch(["Allow"], in: [asker, sheet, home])
        sleep(5)
    }

    func open(_ screen: String) {
        app.terminate()
        app.launchArguments = ["--screen", screen]
        app.launch()
        sleep(8)
    }

    // One test for each step, in the order of their names: a page that does not answer ends only its own step.
    override func setUp() { continueAfterFailure = true }

    func test1Seed() {
        seed.launch()
        sleep(5)
        shot("seed1")
        allow(seed)
        sleep(15)
        shot("seed2")
    }

    func test2Read() {
        app.launch()
        touch(["Skip"], in: [app])
        sleep(4)
        shot("app")
        open("connect")
        shot("connect1")
        touch(["Choose what Paceborne may read"], in: [app])
        sleep(4)
        shot("connect2")
        allow(app)
        sleep(25)
        shot("connect3")
    }

    func test3Write() {
        open("connect")
        touch(["Write my recordings to Health"], in: [app])
        sleep(4)
        shot("write1")
        allow(app)
        shot("write2")
    }

    func test4Pages() {
        for page in ["health", "today", "daily:steps", "activity:newest"] {
            open(page)
            shot("page-" + page.replacingOccurrences(of: ":", with: "-"))
        }
    }

    func test5Run() {
        open("start")
        shot("run1")
        touch(["Start"], in: [app], last: true)
        sleep(70)
        shot("run2")
        touch(["Finish"], in: [app])
        touch(["Finish and save"], in: [app])
        sleep(8)
        shot("run3")
    }

    func test6Look() {
        seed.terminate()
        seed.launchArguments = ["read"]
        seed.launch()
        allow(seed)
        sleep(5)
    }
}
