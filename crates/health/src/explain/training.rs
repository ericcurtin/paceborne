// SPDX-License-Identifier: Apache-2.0
use super::Topic;

pub const TOPICS: &[Topic] = &[
    Topic {
        key: "workout-energy",
        title: "Energy of a workout",
        meaning: "About how many kilocalories the exercises took above those of resting.",
        method: "Each kind of exercise has a value from a public compendium that says how many times the energy of sitting it takes. The values stand for sessions with short pauses, so up to a minute of pause for each set counts like the set.",
        formula: "kcal = (MET - 1) x kg x hours",
        source: "Ainsworth and others 2011, Med Sci Sports Exerc 43:1575-1581.",
        limits: "An estimate. The values are means of groups, and people differ by a third and more. It does not know how hard you worked.",
    },
    Topic {
        key: "best-lift",
        title: "Weight that you could lift once",
        meaning: "A way to compare sets with different weights and repetitions.",
        method: "Worked out from sets of up to twelve repetitions, since the rule gets worse with more. A real single lift is taken as it is.",
        formula: "once = kg x (1 + repetitions / 30)",
        source: "Epley 1985, Poundage Chart, Boyd Epley Workout, Lincoln, Nebraska.",
        limits: "An estimate that can be off by a tenth. It is no reason to try that weight, least of all alone.",
    },
    Topic {
        key: "spot-variability",
        title: "Heart-rate variability of a quiet minute",
        meaning: "How much the time between two heartbeats changes while you sit still.",
        method: "The square root of the mean of the squared differences between neighbouring beats (RMSSD). Beats more than a fifth off the one before are left out. A minute is the least, and a chest strap is needed.",
        formula: "RMSSD = square root of mean((beat - beat before)^2)",
        source: "Task Force of the European Society of Cardiology and the North American Society of Pacing and Electrophysiology 1996, Circulation 93:1043-1065.",
        limits: "Slow breathing raises it at once, so it can only be compared with values taken in the same way. It is not the value of the night and says nothing about illness.",
    },
    Topic {
        key: "calm-pulse",
        title: "Pulse before and after a quiet exercise",
        meaning: "Whether your heart beats slower after breathing exercises or meditation than before.",
        method: "The mean of all readings in the ten minutes before the exercise beside that of the ten minutes after it. Each side needs two readings, and both have to come from the same source.",
        formula: "mean of ten minutes before, mean of ten minutes after",
        source: "Plain arithmetic, no estimate.",
        limits: "Sitting down lowers the pulse as well, with or without an exercise, and so does the evening. What counts is whether it feels good to you.",
    },
];
