// SPDX-License-Identifier: Apache-2.0
//! Daily health: sleep, readiness, stress, movement, the diary, breathing, workouts, goals, the coach
//! and the report.

use crate::model::{App, Screen};
use dioxus::prelude::*;
use paceborne_diary::food::Meal;
use paceborne_health::Kind;
use paceborne_words::rsx;

pub mod aims;
mod bedside;
mod calm;
mod camera;
pub mod chat;
pub mod coach;
pub mod data;
mod dayline;
pub mod diary;
pub mod explain;
pub mod gym;
mod help;
pub mod kind;
pub mod known;
pub mod look;
pub mod night;
mod open;
mod pairs;
pub mod parts;
pub mod past;
pub mod remind;
mod report;
mod rhythm;
mod scene;
pub mod scores;
pub mod settings;
pub mod sleep;
mod sounds;
pub mod sources;
pub mod talk;
pub mod tiles;
pub mod tools;
pub mod voice;

pub use data::{provide, restore, Daily};

#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    Readiness,
    Stress,
    Active,
    Explain(String),
    Explanations,
    Sources,
    SleepSettings,
    /// The phone beside the bed: alarm, snoring, light and noise.
    Bedside,
    /// Heart traces and what the watch said about the rhythm.
    Rhythm,
    Diary,
    /// Everything of one day on the same hours.
    DayLine,
    Water,
    Food,
    AddFood(Meal),
    OwnFoods,
    /// A food of somebody's own by its id, the digits of a barcode, or empty for a new one.
    OwnFood(String),
    Recipe(String),
    Weight,
    Mood,
    Cycle,
    Medicines,
    Medicine(String),
    Pressure,
    Glucose,
    Vitals,
    /// A pulse or the breathing, measured with the camera.
    Camera(Kind),
    Records,
    /// What a file from a clinic holds.
    Clinic,
    Record(String),
    Emergency,
    Calm,
    /// A breathing exercise by its key.
    Breathe(String),
    /// A meditation by its key.
    Sit(String),
    /// Even sounds for falling asleep.
    Sounds,
    Workouts,
    Workout(String),
    Play(String),
    Exercises,
    Exercise(String),
    Programmes,
    WorkoutLog,
    /// A workout of somebody's own, a copy of a ready one, or empty for a new one.
    Builder(String),
    /// A workout from a sentence.
    Wish,
    Aims,
    Badges,
    Level,
    Challenges,
    /// Own bests to beat by a date.
    Beat,
    Journey(String),
    /// The slow story.
    Tale,
    /// Thirty days of one move.
    Thirty(String),
    Recap,
    Reminders,
    Coach,
    Chat,
    Open,
    Report,
    Tools,
    Fast,
    Questions,
    Pairs,
    /// A question about the own values in plain words.
    Talk,
    Tiles,
    Help,
}

impl Page {
    pub fn name(&self) -> &'static str {
        match self {
            Page::Readiness => "Readiness",
            Page::Stress => "Stress",
            Page::Active => "Active minutes",
            Page::Explain(_) => "How it is worked out",
            Page::Explanations => "How everything is worked out",
            Page::Sources => "Sources",
            Page::SleepSettings => "Your sleep",
            Page::Bedside => bedside::NAME,
            Page::Rhythm => rhythm::NAME,
            Page::Diary => "Diary",
            Page::DayLine => "One day",
            Page::Water => "Water",
            Page::Food => "Food",
            Page::AddFood(meal) => meal.name(),
            Page::OwnFoods => "Own foods and recipes",
            Page::OwnFood(_) => "Own food",
            Page::Recipe(_) => "Recipe",
            Page::Weight => "Weight and measures",
            Page::Mood => "Mood and symptoms",
            Page::Cycle => "Cycle",
            Page::Medicines => "Medicines",
            Page::Medicine(_) => "Medicine",
            Page::Pressure => "Blood pressure",
            Page::Glucose => "Blood glucose",
            Page::Vitals => "Other values",
            Page::Camera(Kind::Breathing) => "Breathing by camera",
            Page::Camera(_) => "Pulse by camera",
            Page::Records => "Health records",
            Page::Clinic => "From a clinic",
            Page::Record(_) => "Health record",
            Page::Emergency => "Emergency card",
            Page::Calm => "Breathe and rest",
            Page::Breathe(_) => "Breathing",
            Page::Sit(_) => "Meditation",
            Page::Sounds => "Sounds for the night",
            Page::Workouts => "Workouts",
            Page::Workout(_) | Page::Play(_) => "Workout",
            Page::Exercises => "Exercises",
            Page::Exercise(_) => "Exercise",
            Page::Programmes => "Programmes",
            Page::WorkoutLog => "What you did",
            Page::Builder(_) => "Your own workout",
            Page::Wish => "Workout from a sentence",
            Page::Aims => "Goals and badges",
            Page::Badges => "Badges",
            Page::Level => "Level",
            Page::Challenges => "Challenges",
            Page::Beat => "Beat your own best",
            Page::Journey(_) => "Journey",
            Page::Tale => aims::tale::NAME,
            Page::Thirty(_) => "Thirty days",
            Page::Recap => "Look back",
            Page::Reminders => "Reminders",
            Page::Coach => "Coach",
            Page::Chat => "Ask a language model",
            Page::Open => "Other assistants",
            Page::Report => "Report",
            Page::Tools => "Tools",
            Page::Tiles => "Your values",
            Page::Talk => "What the coach should know",
            Page::Pairs => "What goes together",
            Page::Fast => "Fasting timer",
            Page::Questions => "Questions for a doctor",
            Page::Help => "Help",
        }
    }

    pub fn from_name(name: &str) -> Option<Page> {
        let (name, rest) = name.split_once(':').unwrap_or((name, ""));
        Some(match name {
            "readiness" => Page::Readiness,
            "stress" => Page::Stress,
            "active" => Page::Active,
            "explain" if !rest.is_empty() => Page::Explain(rest.into()),
            "explain" => Page::Explanations,
            "sources" => Page::Sources,
            "sleep-settings" => Page::SleepSettings,
            "night" => Page::Bedside,
            "rhythm" => Page::Rhythm,
            "diary" => Page::Diary,
            "day" => Page::DayLine,
            "water" => Page::Water,
            "food" => Page::Food,
            "add-food" => Page::AddFood(Meal::ALL[rest.parse::<usize>().unwrap_or(0).min(Meal::ALL.len() - 1)]),
            "own-foods" => Page::OwnFoods,
            "own-food" => Page::OwnFood(rest.into()),
            "recipe" => Page::Recipe(rest.into()),
            "weight" => Page::Weight,
            "mood" => Page::Mood,
            "cycle" => Page::Cycle,
            "medicines" => Page::Medicines,
            "medicine" => Page::Medicine(rest.into()),
            "pressure" => Page::Pressure,
            "glucose" => Page::Glucose,
            "vitals" => Page::Vitals,
            "camera" => Page::Camera(if rest == "breathing" { Kind::Breathing } else { Kind::RestingHeart }),
            "records" => Page::Records,
            "clinic" => Page::Clinic,
            "record" => Page::Record(rest.into()),
            "emergency" => Page::Emergency,
            "calm" => Page::Calm,
            "breathe" => Page::Breathe(rest.into()),
            "sit" => Page::Sit(rest.into()),
            "sounds" => Page::Sounds,
            "workouts" => Page::Workouts,
            "workout" => Page::Workout(rest.into()),
            "play" => Page::Play(rest.into()),
            "exercises" => Page::Exercises,
            "exercise" => Page::Exercise(rest.into()),
            "programmes" => Page::Programmes,
            "workout-log" => Page::WorkoutLog,
            "wish" => Page::Wish,
            "builder" => Page::Builder(rest.into()),
            "aims" => Page::Aims,
            "badges" => Page::Badges,
            "level" => Page::Level,
            "challenges" => Page::Challenges,
            "beat" => Page::Beat,
            "journey" => Page::Journey(rest.into()),
            "tale" => Page::Tale,
            "thirty" => Page::Thirty(rest.into()),
            "recap" => Page::Recap,
            "reminders" => Page::Reminders,
            "coach" => Page::Coach,
            "chat" => Page::Chat,
            "open" => Page::Open,
            "report" => Page::Report,
            "tools" => Page::Tools,
            "tiles" => Page::Tiles,
            "talk" => Page::Talk,
            "pairs" => Page::Pairs,
            "fast" => Page::Fast,
            "questions" => Page::Questions,
            "help" => Page::Help,
            _ => return None,
        })
    }
}

pub fn open(app: App, page: Page) {
    app.open(Screen::Daily(page));
}

#[component]
pub fn DailyPage(page: Page) -> Element {
    match page {
        Page::Readiness => rsx! { scores::ReadinessPage {} },
        Page::Stress => rsx! { scores::StressPage {} },
        Page::Active => rsx! { scores::ActivePage {} },
        Page::Explain(topic) => rsx! { explain::ExplainPage { topic } },
        Page::Explanations => rsx! { explain::Explanations {} },
        Page::Sources => rsx! { sources::SourcesPage {} },
        Page::SleepSettings => rsx! { sleep::SleepSettings {} },
        Page::Bedside => rsx! { bedside::BedsidePage {} },
        Page::Rhythm => rsx! { rhythm::RhythmPage {} },
        Page::Diary => rsx! { diary::DiaryPage {} },
        Page::DayLine => rsx! { dayline::DayLinePage {} },
        Page::Water => rsx! { diary::water::WaterPage {} },
        Page::Food => rsx! { diary::food::FoodPage {} },
        Page::AddFood(meal) => rsx! { diary::food_add::AddFood { meal } },
        Page::OwnFoods => rsx! { diary::food_own::OwnFoods {} },
        Page::OwnFood(id) => rsx! { diary::food_own::OwnFood { id } },
        Page::Recipe(id) => rsx! { diary::food_own::RecipePage { id } },
        Page::Weight => rsx! { diary::weight::WeightPage {} },
        Page::Mood => rsx! { diary::mind::MoodPage {} },
        Page::Cycle => rsx! { diary::cycle::CyclePage {} },
        Page::Medicines => rsx! { diary::medicine::MedicinesPage {} },
        Page::Medicine(id) => rsx! { diary::medicine::MedicinePage { id } },
        Page::Pressure => rsx! { diary::vitals::PressurePage {} },
        Page::Glucose => rsx! { diary::vitals::GlucosePage {} },
        Page::Vitals => rsx! { diary::vitals::VitalsPage {} },
        Page::Camera(kind) => rsx! { camera::CameraPage { kind } },
        Page::Records => rsx! { diary::records::RecordsPage {} },
        Page::Clinic => rsx! { diary::clinic::ClinicPage {} },
        Page::Record(id) => rsx! { diary::records::RecordPage { id } },
        Page::Emergency => rsx! { diary::records::EmergencyPage {} },
        Page::Calm => rsx! { calm::CalmPage {} },
        Page::Breathe(kind) => rsx! { calm::BreathePage { kind } },
        Page::Sit(kind) => rsx! { calm::SitPage { kind } },
        Page::Sounds => rsx! { sounds::SoundsPage {} },
        Page::Workouts => rsx! { gym::WorkoutsPage {} },
        Page::Workout(id) => rsx! { gym::WorkoutPage { id } },
        Page::Play(id) => rsx! { gym::play::PlayPage { id } },
        Page::Exercises => rsx! { gym::exercises::ExercisesPage {} },
        Page::Exercise(kind) => rsx! { gym::exercises::ExercisePage { kind } },
        Page::Programmes => rsx! { gym::ProgrammesPage {} },
        Page::WorkoutLog => rsx! { gym::LogPage {} },
        Page::Builder(id) => rsx! { gym::builder::BuilderPage { id } },
        Page::Wish => rsx! { gym::wish::WishPage {} },
        Page::Aims => rsx! { aims::AimsPage {} },
        Page::Badges => rsx! { aims::badges::BadgesPage {} },
        Page::Level => rsx! { aims::LevelPage {} },
        Page::Challenges => rsx! { aims::challenges::ChallengesPage {} },
        Page::Beat => rsx! { aims::beat::BeatPage {} },
        Page::Journey(kind) => rsx! { aims::challenges::JourneyPage { kind } },
        Page::Tale => rsx! { aims::tale::TalePage {} },
        Page::Thirty(kind) => rsx! { aims::thirty_days::ThirtyPage { kind } },
        Page::Recap => rsx! { aims::recap::RecapPage {} },
        Page::Reminders => rsx! { remind::RemindersPage {} },
        Page::Coach => rsx! { coach::CoachPage {} },
        Page::Chat => rsx! { chat::ChatPage {} },
        Page::Open => rsx! { open::OpenPage {} },
        Page::Report => rsx! { report::ReportPage {} },
        Page::Pairs => rsx! { pairs::PairsPage {} },
        Page::Talk => rsx! { talk::TalkPage {} },
        Page::Tiles => rsx! { tiles::TilesPage {} },
        Page::Tools => rsx! { tools::ToolsPage {} },
        Page::Fast => rsx! { tools::FastPage {} },
        Page::Questions => rsx! { tools::QuestionsPage {} },
        Page::Help => rsx! { help::HelpPage {} },
    }
}
