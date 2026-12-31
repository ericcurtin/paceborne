// SPDX-License-Identifier: Apache-2.0
import Foundation
import HealthKit

/// Measures the heart rate. The system does so every few seconds only during a workout. The workout
/// is thrown away at the end, because the phone keeps the recording.
final class Heart: NSObject, HKLiveWorkoutBuilderDelegate, HKWorkoutSessionDelegate {
    /// Beats per minute, or 0 when they are not known any more. Called on the main thread.
    var changed: (Int) -> Void = { _ in }
    private let store = HKHealthStore()
    private let rate = HKQuantityType(.heartRate)
    private var session: HKWorkoutSession?
    private var builder: HKLiveWorkoutBuilder?
    private var asking = false
    private var refused = false
    private var last = 0
    private var measured = 0.0
    private var again: Timer?

    func want(_ on: Bool) {
        if on && session == nil && !asking && !refused { ask() }
        if !on && session != nil { end() }
    }

    private func ask() {
        guard HKHealthStore.isHealthDataAvailable() else { return refused = true }
        asking = true
        store.requestAuthorization(toShare: [.workoutType()], read: [rate]) { [weak self] _, _ in
            DispatchQueue.main.async {
                self?.asking = false
                self?.start()
            }
        }
    }

    private func start() {
        let how = HKWorkoutConfiguration()
        how.activityType = .other
        guard session == nil, let new = try? HKWorkoutSession(healthStore: store, configuration: how) else {
            return refused = true
        }
        let builder = new.associatedWorkoutBuilder()
        builder.dataSource = HKLiveWorkoutDataSource(healthStore: store, workoutConfiguration: how)
        builder.delegate = self
        new.delegate = self
        (session, self.builder) = (new, builder)
        new.startActivity(with: Date())
        builder.beginCollection(withStart: Date()) { _, _ in }
        // The phone hears a steady heart too, but no value that is old.
        again = Timer.scheduledTimer(withTimeInterval: 2, repeats: true) { [weak self] _ in self?.repeatLast() }
    }

    private func end() {
        again?.invalidate()
        session?.end()
        builder?.discardWorkout()
        (session, builder, last) = (nil, nil, 0)
        changed(0)
    }

    private func repeatLast() {
        guard last > 0 else { return }
        if Phone.uptime - measured > 20 { last = 0 }
        changed(last)
    }

    func workoutBuilder(_ builder: HKLiveWorkoutBuilder, didCollectDataOf types: Set<HKSampleType>) {
        guard types.contains(rate), let value = builder.statistics(for: rate)?.mostRecentQuantity() else { return }
        let bpm = Int(value.doubleValue(for: .count().unitDivided(by: .minute())).rounded())
        DispatchQueue.main.async {
            guard self.session != nil, (25...240).contains(bpm) else { return }
            (self.last, self.measured) = (bpm, Phone.uptime)
            self.changed(bpm)
        }
    }

    func workoutBuilderDidCollectEvent(_: HKLiveWorkoutBuilder) {}

    func workoutSession(
        _: HKWorkoutSession, didChangeTo _: HKWorkoutSessionState, from _: HKWorkoutSessionState, date _: Date
    ) {}

    /// Another app has begun a workout, or the right is missing.
    func workoutSession(_: HKWorkoutSession, didFailWithError _: Error) {
        DispatchQueue.main.async {
            self.refused = true
            self.end()
        }
    }
}
