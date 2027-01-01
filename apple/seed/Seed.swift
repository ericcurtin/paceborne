// SPDX-License-Identifier: Apache-2.0
// Only for a simulator: writes made-up samples to Health, as a watch or another app would.
import HealthKit
import UIKit

/// Keeps a line for the script outside of the simulator.
func say(_ words: Any...) {
    let file = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0].appendingPathComponent("said.txt")
    let old = (try? String(contentsOf: file, encoding: .utf8)) ?? ""
    try? (old + words.map { "\($0)" }.joined(separator: " ") + "\n").write(to: file, atomically: true, encoding: .utf8)
}

@main
final class Seed: UIResponder, UIApplicationDelegate {
    var window: UIWindow?
    let store = HKHealthStore()

    func application(
        _ application: UIApplication, didFinishLaunchingWithOptions options: [UIApplication.LaunchOptionsKey: Any]?
    ) -> Bool {
        window = UIWindow(frame: UIScreen.main.bounds)
        window?.rootViewController = UIViewController()
        window?.makeKeyAndVisible()
        if CommandLine.arguments.contains("read") {
            read()
            return true
        }
        let numbers: [HKQuantityTypeIdentifier] = [
            .stepCount, .heartRate, .restingHeartRate, .bodyMass, .flightsClimbed, .oxygenSaturation,
            .heartRateVariabilitySDNN, .distanceWalkingRunning,
        ]
        let types = Set(numbers.map { HKQuantityType($0) as HKSampleType } + [HKCategoryType(.sleepAnalysis), .workoutType()])
        store.requestAuthorization(toShare: types, read: []) { good, error in
            say("ASKED", good, error?.localizedDescription ?? "")
            self.store.save(self.samples()) { good, error in
                say("SAVED", good, error?.localizedDescription ?? "")
                self.workout()
            }
        }
        return true
    }

    func at(_ day: Int, _ hour: Int, _ minute: Int = 0) -> Date {
        let calendar = Calendar.current
        let then = calendar.date(byAdding: .day, value: -day, to: calendar.startOfDay(for: Date()))!
        return calendar.date(bySettingHour: hour, minute: minute, second: 0, of: then)!
    }

    func samples() -> [HKSample] {
        func number(_ id: HKQuantityTypeIdentifier, _ unit: String, _ value: Double, _ from: Date, _ to: Date) -> HKSample {
            HKQuantitySample(
                type: HKQuantityType(id), quantity: HKQuantity(unit: HKUnit(from: unit), doubleValue: value), start: from, end: to)
        }
        var all: [HKSample] = []
        for day in 1...7 {
            for hour in 8...19 {
                let steps = Double(400 + (day * 37 + hour * 91) % 500)
                all.append(number(.stepCount, "count", steps, at(day, hour), at(day, hour, 40)))
            }
            for quarter in 0..<96 {
                let time = at(day, quarter / 4, quarter % 4 * 15)
                let beat = quarter < 28 ? 52 + quarter % 5 : 68 + (quarter * 7 + day) % 30
                all.append(number(.heartRate, "count/min", Double(beat), time, time))
            }
            all.append(number(.restingHeartRate, "count/min", Double(53 + day % 3), at(day, 8), at(day, 8)))
            all.append(number(.heartRateVariabilitySDNN, "ms", Double(44 + day), at(day, 4), at(day, 4)))
            all.append(number(.oxygenSaturation, "%", 0.97, at(day, 4), at(day, 4)))
            all.append(number(.bodyMass, "kg", 72 + Double(day) / 10, at(day, 7, 30), at(day, 7, 30)))
            all.append(number(.flightsClimbed, "count", 6, at(day, 12), at(day, 12, 30)))
            let phases: [(HKCategoryValueSleepAnalysis, Int, Int)] = [
                (.asleepCore, 0, 50), (.asleepDeep, 50, 110), (.asleepCore, 110, 200), (.asleepREM, 200, 230),
                (.awake, 230, 240), (.asleepCore, 240, 360), (.asleepREM, 360, 410),
            ]
            for (phase, from, to) in phases {
                let bed = at(day, 0, 10)
                all.append(HKCategorySample(
                    type: HKCategoryType(.sleepAnalysis), value: phase.rawValue,
                    start: bed.addingTimeInterval(Double(from) * 60), end: bed.addingTimeInterval(Double(to) * 60)))
            }
        }
        return all
    }

    func workout() {
        let about = HKWorkoutConfiguration()
        about.activityType = .running
        let builder = HKWorkoutBuilder(healthStore: store, configuration: about, device: nil)
        let (from, to) = (at(1, 17), at(1, 17, 31))
        let way = HKQuantitySample(
            type: HKQuantityType(.distanceWalkingRunning), quantity: HKQuantity(unit: .meter(), doubleValue: 5210),
            start: from, end: to)
        builder.beginCollection(withStart: from) { _, _ in
            builder.add([way]) { _, _ in
                builder.endCollection(withEnd: to) { _, _ in
                    builder.finishWorkout { workout, error in
                        say("WORKOUT", workout != nil, error?.localizedDescription ?? "")
                    }
                }
            }
        }
    }

    /// What other apps wrote.
    func read() {
        store.requestAuthorization(toShare: [], read: [.workoutType(), HKSeriesType.workoutRoute()]) { _, _ in
            let query = HKSampleQuery(sampleType: .workoutType(), predicate: nil, limit: 20, sortDescriptors: nil) { _, found, error in
                say("FOUND", found?.count ?? 0, error?.localizedDescription ?? "")
                for workout in found ?? [] {
                    say("FROM", workout.sourceRevision.source.name, workout)
                }
            }
            self.store.execute(query)
        }
    }
}
