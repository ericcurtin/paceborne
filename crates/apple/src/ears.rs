// SPDX-License-Identifier: Apache-2.0
//! Heart rate from earphones that measure it. They hand it to the system, not to apps, and only while
//! a workout runs. So a workout of the system runs beside a recording and is thrown away at the end.

use block2::RcBlock;
use objc2::{available, rc::Retained, runtime::Bool, AnyThread};
use objc2_foundation::{NSArray, NSDate, NSError, NSSet, NSString};
use objc2_health_kit::{
    HKAnchoredObjectQuery, HKAuthorizationStatus, HKDeletedObject, HKHealthStore, HKLiveWorkoutBuilder,
    HKLiveWorkoutDataSource, HKObjectType, HKQuantitySample, HKQuery, HKQueryAnchor, HKQueryOptions, HKSample, HKUnit,
    HKWorkoutActivityType, HKWorkoutConfiguration, HKWorkoutSession, HKWorkoutSessionLocationType,
};
use std::{
    ptr::NonNull,
    sync::{Arc, Mutex, PoisonError},
};

/// Stands where a sensor has its Bluetooth address.
pub const ADDRESS: &str = "earphones";

const RATE: &str = "HKQuantityTypeIdentifierHeartRate";

/// Before this version only a watch could run a workout.
pub fn is_there() -> bool {
    available!(ios = 26.0) && crate::health::is_there()
}

struct Workout {
    store: Retained<HKHealthStore>,
    session: Retained<HKWorkoutSession>,
    builder: Retained<HKLiveWorkoutBuilder>,
    query: Retained<HKAnchoredObjectQuery>,
}

// SAFETY: the store, the session and its builder may be used from every thread, and the query is only
// handed back to the store.
unsafe impl Send for Workout {}

impl Drop for Workout {
    fn drop(&mut self) {
        // SAFETY: as above. What is thrown away is the workout; the recording is kept by Paceborne.
        unsafe {
            self.store.stopQuery(&self.query);
            self.session.end();
            self.builder.discardWorkout();
        }
    }
}

#[derive(Default)]
enum Place {
    #[default]
    Waiting,
    Runs(#[expect(dead_code, reason = "ends the workout when it is dropped")] Workout),
    Over,
}

/// Hears the heart rate until this is dropped.
pub struct Hearing(Arc<Mutex<Place>>);

impl Drop for Hearing {
    fn drop(&mut self) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Place::Over;
    }
}

/// Beats per minute as they come. The app has to be open, and the system asks for permission once.
pub fn start(tell: impl Fn(u8) + Send + Sync + 'static) -> Hearing {
    let place = Arc::new(Mutex::new(Place::Waiting));
    let hearing = Hearing(place.clone());
    if !is_there() {
        return hearing;
    }
    let tell = Arc::new(tell);
    let begin = move || {
        let mut place = place.lock().unwrap_or_else(PoisonError::into_inner);
        if matches!(*place, Place::Waiting) {
            if let Some(workout) = run(tell.clone()) {
                *place = Place::Runs(workout);
            }
        }
    };
    // SAFETY: the store may be used from every thread, and the block owns what it uses.
    unsafe {
        let store = HKHealthStore::new();
        let workouts = HKObjectType::workoutType();
        if store.authorizationStatusForType(&workouts) != HKAuthorizationStatus::NotDetermined {
            begin();
            return hearing;
        }
        let write = NSSet::from_retained_slice(&[Retained::into_super(workouts)]);
        let read = HKObjectType::quantityTypeForIdentifier(&NSString::from_str(RATE))
            .map(|r| NSSet::from_retained_slice(&[Retained::into_super(Retained::into_super(r))]));
        let hold = store.clone();
        let answer = RcBlock::new(move |good: Bool, _: *mut NSError| {
            let _ = &hold;
            if good.as_bool() {
                begin();
            }
        });
        store.requestAuthorizationToShareTypes_readTypes_completion(Some(&write), read.as_deref(), &answer);
    }
    hearing
}

fn run(tell: Arc<impl Fn(u8) + Send + Sync + 'static>) -> Option<Workout> {
    let heard = move |found: *mut NSArray<HKSample>| {
        // SAFETY: the system passes a list or nothing, and the unit fits the kind.
        let newest = unsafe {
            found.as_ref().and_then(|all| {
                let all: Vec<_> = all.iter().filter_map(|s| s.downcast::<HKQuantitySample>().ok()).collect();
                let last = all.into_iter().max_by_key(|s| crate::ms(&s.endDate()))?;
                Some(last.quantity().doubleValueForUnit(&HKUnit::unitFromString(&NSString::from_str("count/min"))))
            })
        };
        if let Some(beats) = newest.filter(|b| (20.0..=250.0).contains(b)) {
            tell(beats.round() as u8);
        }
    };
    let block = RcBlock::new(
        move |_: NonNull<HKAnchoredObjectQuery>,
              found: *mut NSArray<HKSample>,
              _: *mut NSArray<HKDeletedObject>,
              _: *mut HKQueryAnchor,
              _: *mut NSError| heard(found),
    );
    // SAFETY: the blocks own what they use, and the store keeps copies of them.
    unsafe {
        let store = HKHealthStore::new();
        let about = HKWorkoutConfiguration::new();
        about.setActivityType(HKWorkoutActivityType::Other);
        about.setLocationType(HKWorkoutSessionLocationType::Unknown);
        let session =
            HKWorkoutSession::initWithHealthStore_configuration_error(HKWorkoutSession::alloc(), &store, &about)
                .ok()?;
        let builder = session.associatedWorkoutBuilder();
        builder.setDataSource(Some(&HKLiveWorkoutDataSource::initWithHealthStore_workoutConfiguration(
            HKLiveWorkoutDataSource::alloc(),
            &store,
            Some(&about),
        )));
        let now = NSDate::now();
        session.startActivityWithDate(Some(&now));
        builder.beginCollectionWithStartDate_completion(&now, &RcBlock::new(|_: Bool, _: *mut NSError| ()));
        let of = HKObjectType::quantityTypeForIdentifier(&NSString::from_str(RATE))?;
        let when = HKQuery::predicateForSamplesWithStartDate_endDate_options(Some(&now), None, HKQueryOptions::empty());
        let query = HKAnchoredObjectQuery::initWithType_predicate_anchor_limit_resultsHandler(
            HKAnchoredObjectQuery::alloc(),
            &of,
            Some(&when),
            None,
            0,
            &block,
        );
        query.setUpdateHandler(Some(&block));
        store.executeQuery(&query);
        Some(Workout { store, session, builder, query })
    }
}
