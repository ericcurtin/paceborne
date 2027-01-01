// SPDX-License-Identifier: Apache-2.0
//! Reads and writes HealthKit, the store where the phone, a watch and other apps keep health data.

use block2::RcBlock;
use objc2::{
    msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool},
    AnyThread,
};
use objc2_core_location::{CLLocation, CLLocationCoordinate2D};
use objc2_foundation::{NSArray, NSDate, NSDictionary, NSError, NSNumber, NSSet, NSString, NSTimeZone, NSUserDefaults};
use objc2_health_kit::{
    HKAnchoredObjectQuery, HKAuthorizationStatus, HKCategorySample, HKDeletedObject, HKHealthStore,
    HKMetadataKeySyncIdentifier, HKMetadataKeySyncVersion, HKObjectType, HKQuantity, HKQuantitySample, HKQuery,
    HKQueryAnchor, HKQueryOptions, HKSample, HKSampleType, HKSeriesType, HKUnit, HKWorkout, HKWorkoutActivityType,
    HKWorkoutBuilder, HKWorkoutConfiguration, HKWorkoutRoute, HKWorkoutRouteBuilder,
};
use paceborne_health::{
    apple::{self, Sample},
    connect::Batch,
};
use std::{
    collections::HashSet,
    ptr::NonNull,
    sync::{
        mpsc::{channel, Sender},
        Mutex, PoisonError,
    },
    time::Duration,
};

pub const OWN: &str = "io.github.ericcurtin.paceborne";
const WAIT: Duration = Duration::from_secs(60);
const DISTANCE: &str = "HKQuantityTypeIdentifierDistanceWalkingRunning";
const RIDE: &str = "HKQuantityTypeIdentifierDistanceCycling";
const WEIGHT: &str = "HKQuantityTypeIdentifierBodyMass";

pub fn is_there() -> bool {
    // SAFETY: a question to the class.
    unsafe { HKHealthStore::isHealthDataAvailable() }
}

fn sample_type(id: &str) -> Option<Retained<HKSampleType>> {
    let id = NSString::from_str(id);
    // SAFETY: an unknown name gives nothing.
    unsafe {
        if id.to_string().starts_with("HKCategoryType") {
            HKObjectType::categoryTypeForIdentifier(&id).map(Retained::into_super)
        } else {
            HKObjectType::quantityTypeForIdentifier(&id).map(Retained::into_super)
        }
    }
}

fn workouts() -> Retained<HKSampleType> {
    // SAFETY: a constant of the system.
    Retained::into_super(unsafe { HKObjectType::workoutType() })
}

fn routes() -> Retained<HKSampleType> {
    // SAFETY: a constant of the system.
    Retained::into_super(unsafe { HKSeriesType::workoutRouteType() })
}

/// Shows the page of the system where somebody chooses what may be read, or what may be written.
/// The system does not tell what was chosen; `done` hears whether the page could be shown.
pub fn ask(write: bool, done: impl Fn(Result<(), String>) + 'static) {
    let names = apple::QUANTITIES.iter().map(|q| q.id).chain(apple::NOTED).chain([
        apple::SLEEP,
        apple::SYSTOLIC,
        apple::DIASTOLIC,
    ]);
    let types: Vec<Retained<HKObjectType>> =
        names.filter_map(sample_type).chain([workouts()]).map(Retained::into_super).collect();
    let types = (!write).then(|| NSSet::from_retained_slice(&types));
    let own = [workouts(), routes()].into_iter().chain([DISTANCE, RIDE, WEIGHT].into_iter().filter_map(sample_type));
    let own = write.then(|| NSSet::from_retained_slice(&own.collect::<Vec<_>>()));
    // SAFETY: the block owns everything that it uses; the reason is in Info.plist.
    unsafe {
        let store = HKHealthStore::new();
        let hold = store.clone();
        let answer = RcBlock::new(move |good: Bool, error: *mut NSError| {
            let _ = &hold;
            done(if good.as_bool() { Ok(()) } else { Err(why(error)) });
        });
        store.requestAuthorizationToShareTypes_readTypes_completion(own.as_deref(), types.as_deref(), &answer);
    }
}

fn why(error: *mut NSError) -> String {
    // SAFETY: the system passes an object or nothing.
    unsafe { error.as_ref() }.map_or_else(|| "no reason given".into(), |e| e.localizedDescription().to_string())
}

/// Keeps the name people know an app or a watch by. HealthKit tells it only with the samples.
fn learn(app: &str, name: &NSString) {
    static KNOWN: Mutex<Option<HashSet<String>>> = Mutex::new(None);
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if known.get_or_insert_default().insert(app.into()) {
        // SAFETY: a text is a value the settings can hold.
        unsafe {
            NSUserDefaults::standardUserDefaults()
                .setObject_forKey(Some(name), &NSString::from_str(&format!("from:{app}")));
        }
    }
}

pub fn app_name(app: &str) -> Option<String> {
    let name = NSUserDefaults::standardUserDefaults().stringForKey(&NSString::from_str(&format!("from:{app}")));
    name.map(|n| n.to_string())
}

/// What came with one sample besides the number.
fn common(sample: &HKSample, value: f64) -> Sample {
    // SAFETY: plain values of an object that lives through the call.
    unsafe {
        let start = sample.startDate();
        let device = sample.device();
        let text = |t: Option<Retained<NSString>>| t.map(|t| t.to_string()).unwrap_or_default();
        let source = sample.sourceRevision().source();
        let app = source.bundleIdentifier().to_string();
        learn(&app, &source.name());
        let name = device.map(|d| [text(d.manufacturer()), text(d.model())].join(" ").trim().to_string());
        Sample {
            id: sample.UUID().UUIDString().to_string(),
            app,
            device: name.unwrap_or_default(),
            offset_min: (NSTimeZone::localTimeZone().secondsFromGMTForDate(&start) / 60) as i32,
            start_ms: crate::ms(&start),
            end_ms: crate::ms(&sample.endDate()),
            value,
        }
    }
}

type Answer<T> = Result<(Vec<T>, Vec<String>), String>;

/// All samples of one kind since a moment, and the names of those that are gone. Waits for them.
fn samples<T: Send + 'static>(
    store: &HKHealthStore,
    of: &HKSampleType,
    since_ms: i64,
    read: impl Fn(&HKSample) -> Option<T> + 'static,
) -> Answer<T> {
    let (sender, answer) = channel::<Answer<T>>();
    let handler = RcBlock::new(
        move |_: NonNull<HKAnchoredObjectQuery>,
              found: *mut NSArray<HKSample>,
              gone: *mut NSArray<HKDeletedObject>,
              _: *mut HKQueryAnchor,
              error: *mut NSError| {
            let sender: &Sender<_> = &sender;
            // SAFETY: the system passes objects or nothing.
            let (found, gone) = unsafe { (found.as_ref(), gone.as_ref()) };
            let _ = sender.send(match found {
                None => Err(why(error)),
                Some(found) => Ok((
                    found.iter().filter_map(|s| read(&s)).collect(),
                    // SAFETY: a plain value.
                    gone.map(|g| g.iter().map(|d| unsafe { d.UUID() }.UUIDString().to_string()).collect())
                        .unwrap_or_default(),
                )),
            });
        },
    );
    // SAFETY: the block owns everything that it uses, and the query keeps a copy of it.
    unsafe {
        let from = NSDate::dateWithTimeIntervalSince1970(since_ms as f64 / 1000.0);
        let when =
            HKQuery::predicateForSamplesWithStartDate_endDate_options(Some(&from), None, HKQueryOptions::empty());
        let query = HKAnchoredObjectQuery::initWithType_predicate_anchor_limit_resultsHandler(
            HKAnchoredObjectQuery::alloc(),
            of,
            Some(&when),
            None,
            0,
            &handler,
        );
        store.executeQuery(&query);
        let got = answer.recv_timeout(WAIT);
        store.stopQuery(&query);
        got.unwrap_or_else(|_| Err("no answer".into()))
    }
}

/// What one read brought.
#[derive(Debug, Default)]
pub struct Read {
    pub count: usize,
    pub failed: Vec<(String, String)>,
}

/// Reads everything since a moment and gives it kind by kind. Has to run on a thread of its own.
pub fn read(since_ms: i64, mut give: impl FnMut(Batch) -> bool) -> Read {
    // SAFETY: the store may be used from every thread.
    let store = unsafe { HKHealthStore::new() };
    let mut out = Read::default();
    let mut keep = |name: &str, count: usize, batch: Batch| {
        if give(apple::foreign(batch, OWN)) {
            out.count += count;
        } else {
            out.failed.push((name.into(), "could not be stored".into()));
        }
    };
    let mut failed = Vec::new();
    let numbers = |id: &str, unit: &'static str| {
        let of = sample_type(id).ok_or("this phone does not know it")?;
        samples(&store, &of, since_ms, move |s| {
            let s = s.downcast_ref::<HKQuantitySample>()?;
            // SAFETY: the unit fits the kind, as the table says.
            let value = unsafe { s.quantity().doubleValueForUnit(&HKUnit::unitFromString(&NSString::from_str(unit))) };
            Some(common(s, value))
        })
    };
    for q in &apple::QUANTITIES {
        match numbers(q.id, q.unit) {
            Ok((all, deleted)) => {
                keep(q.id, all.len(), Batch { readings: apple::readings(q, &all), deleted, ..Batch::default() });
            }
            Err(why) => failed.push((q.id.into(), why)),
        }
    }
    match (numbers(apple::SYSTOLIC, apple::PRESSURE_UNIT), numbers(apple::DIASTOLIC, apple::PRESSURE_UNIT)) {
        (Ok((high, deleted)), Ok((low, _))) => {
            keep(
                apple::SYSTOLIC,
                high.len(),
                Batch { readings: apple::pressure(&high, &low), deleted, ..Batch::default() },
            );
        }
        (Err(why), _) | (_, Err(why)) => failed.push((apple::SYSTOLIC.into(), why)),
    }
    let words = |id: &str| {
        let of = sample_type(id).ok_or("this phone does not know it")?;
        samples(&store, &of, since_ms, |s| {
            // SAFETY: a plain value.
            let word = unsafe { s.downcast_ref::<HKCategorySample>()?.value() };
            Some(common(s, word as f64))
        })
    };
    for id in apple::NOTED {
        match words(id) {
            Ok((all, deleted)) => {
                // Nothing of its own comes back: Paceborne writes none of these.
                keep(id, all.len(), Batch { deleted, ..apple::noted(id, &all) });
            }
            Err(why) => failed.push((id.into(), why)),
        }
    }
    match words(apple::SLEEP) {
        Ok((all, _)) => keep(apple::SLEEP, all.len(), Batch { sleeps: apple::sleeps(&all), ..Batch::default() }),
        Err(why) => failed.push((apple::SLEEP.into(), why)),
    }
    let found = samples(&store, &workouts(), since_ms, |s| {
        let w = s.downcast_ref::<HKWorkout>()?;
        // SAFETY: plain values; the length is in a unit of length.
        let (kind, meters) = unsafe {
            #[allow(deprecated)]
            let meters = w.totalDistance().map(|d| d.doubleValueForUnit(&HKUnit::meterUnit()));
            (w.workoutActivityType().0, meters)
        };
        Some((common(s, kind as f64), meters))
    });
    match found {
        Ok((all, deleted)) => {
            let activities = all.iter().map(|(s, meters)| (apple::activity(s, *meters), Vec::new())).collect();
            keep("workouts", all.len(), Batch { activities, deleted, ..Batch::default() });
        }
        Err(why) => failed.push(("workouts".into(), why)),
    }
    out.failed.extend(failed);
    out
}

/// One recording for the store.
#[derive(Clone, Debug, Default)]
pub struct Workout {
    pub id: String,
    /// A number of `HKWorkoutActivityType`.
    pub sport: u64,
    pub start_ms: i64,
    pub end_ms: i64,
    pub meters: f64,
    /// Moment, latitude, longitude and metres above the sea.
    pub route: Vec<(i64, f64, f64, Option<f64>)>,
}

/// An object with the same name replaces the one before, so nothing is ever there twice.
fn named(id: &str) -> Retained<NSDictionary<NSString, AnyObject>> {
    let (id, version) = (NSString::from_str(id), NSNumber::new_i64(1));
    // SAFETY: constants of the system.
    let keys = unsafe { [HKMetadataKeySyncIdentifier, HKMetadataKeySyncVersion] };
    let values: [Retained<AnyObject>; 2] = [id.into_super().into(), version.into_super().into_super().into()];
    NSDictionary::from_retained_objects(&keys, &values)
}

fn may_write(store: &HKHealthStore, of: &HKObjectType) -> bool {
    // SAFETY: a question to the store.
    unsafe { store.authorizationStatusForType(of) == HKAuthorizationStatus::SharingAuthorized }
}

/// Waits for the answer of one step.
fn step(start: impl FnOnce(&block2::DynBlock<dyn Fn(Bool, *mut NSError)>)) -> Result<(), String> {
    let (sender, answer) = channel();
    let block = RcBlock::new(move |good: Bool, error: *mut NSError| {
        let _ = sender.send(if good.as_bool() { Ok(()) } else { Err(why(error)) });
    });
    start(&block);
    answer.recv_timeout(WAIT).unwrap_or_else(|_| Err("no answer".into()))
}

fn quantity(id: &str, unit: &HKUnit, value: f64, span: (i64, i64), name: &str) -> Option<Retained<HKQuantitySample>> {
    // SAFETY: the unit fits the kind, and the end is not before the start.
    unsafe {
        let of = HKObjectType::quantityTypeForIdentifier(&NSString::from_str(id))?;
        Some(HKQuantitySample::quantitySampleWithType_quantity_startDate_endDate_metadata(
            &of,
            &HKQuantity::quantityWithUnit_doubleValue(unit, value),
            &date(span.0),
            &date(span.1),
            Some(&named(name)),
        ))
    }
}

fn date(ms: i64) -> Retained<NSDate> {
    NSDate::dateWithTimeIntervalSince1970(ms as f64 / 1000.0)
}

/// Writes one weight. False when that is not allowed. Has to run on a thread of its own.
pub fn write_weight(id: &str, at_ms: i64, kilograms: f64) -> Result<bool, String> {
    // SAFETY: the store may be used from every thread; the objects live through the call.
    unsafe {
        let store = HKHealthStore::new();
        let unit = HKUnit::unitFromString(&NSString::from_str("kg"));
        let Some(sample) = quantity(WEIGHT, &unit, kilograms, (at_ms, at_ms), id) else { return Ok(false) };
        if !may_write(&store, &sample.sampleType()) {
            return Ok(false);
        }
        step(|done| store.saveObject_withCompletion(&sample, done)).map(|()| true)
    }
}

/// Writes one recording with its distance and route, as far as that is allowed.
/// False when it is not. Has to run on a thread of its own.
pub fn write_workout(w: &Workout) -> Result<bool, String> {
    // SAFETY: these objects may be used from every thread, and every step waits for the one before.
    unsafe {
        let store = HKHealthStore::new();
        if !may_write(&store, &workouts()) {
            return Ok(false);
        }
        let about = HKWorkoutConfiguration::new();
        about.setActivityType(HKWorkoutActivityType(w.sport as _));
        let builder =
            HKWorkoutBuilder::initWithHealthStore_configuration_device(HKWorkoutBuilder::alloc(), &store, &about, None);
        step(|done| builder.beginCollectionWithStartDate_completion(&date(w.start_ms), done))?;
        let of = if about.activityType() == HKWorkoutActivityType::Cycling { RIDE } else { DISTANCE };
        let distance =
            quantity(of, &HKUnit::meterUnit(), w.meters, (w.start_ms, w.end_ms), &format!("{}-distance", w.id))
                .filter(|d| w.meters > 0.0 && may_write(&store, &d.sampleType()));
        if let Some(distance) = distance {
            let all = NSArray::from_retained_slice(&[Retained::into_super(distance)]);
            step(|done| builder.addSamples_completion(&all, done))?;
        }
        step(|done| builder.addMetadata_completion(&named(&w.id), done))?;
        step(|done| builder.endCollectionWithEndDate_completion(&date(w.end_ms), done))?;
        let (sender, answer) = channel();
        let block = RcBlock::new(move |made: *mut HKWorkout, error: *mut NSError| {
            let _ = sender.send(Retained::retain(made).ok_or_else(|| why(error)));
        });
        builder.finishWorkoutWithCompletion(&block);
        let made = answer.recv_timeout(WAIT).unwrap_or_else(|_| Err("no answer".into()))?;
        if w.route.len() > 1 && may_write(&store, &routes()) {
            // The workout is there already, so a route that fails is not tried again.
            let _ = write_route(&store, &made, &w.route);
        }
        Ok(true)
    }
}

/// # Safety
/// Not on the main thread, because it waits.
unsafe fn write_route(
    store: &HKHealthStore,
    workout: &HKWorkout,
    route: &[(i64, f64, f64, Option<f64>)],
) -> Result<(), String> {
    let builder = HKWorkoutRouteBuilder::initWithHealthStore_device(HKWorkoutRouteBuilder::alloc(), store, None);
    let places: Vec<Retained<CLLocation>> = route
        .iter()
        .map(|&(ms, latitude, longitude, high)| {
            let at = CLLocationCoordinate2D { latitude, longitude };
            let up = if high.is_some() { 10.0 } else { -1.0 };
            msg_send![CLLocation::alloc(), initWithCoordinate: at, altitude: high.unwrap_or(0.0),
                horizontalAccuracy: 10.0_f64, verticalAccuracy: up, timestamp: &*date(ms)]
        })
        .collect();
    let places = NSArray::from_retained_slice(&places);
    step(|done| builder.insertRouteData_completion(&places, done))?;
    let (sender, answer) = channel();
    let block = RcBlock::new(move |_: *mut HKWorkoutRoute, error: *mut NSError| {
        let _ = sender.send(if error.is_null() { Ok(()) } else { Err(why(error)) });
    });
    builder.finishRouteWithWorkout_metadata_completion(workout, None, &block);
    answer.recv_timeout(WAIT).unwrap_or_else(|_| Err("no answer".into()))
}
