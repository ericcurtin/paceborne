// SPDX-License-Identifier: Apache-2.0
//! What every number means, how it is made and how far it can be trusted. The app shows these
//! texts, and docs/TRAINING.md holds the same.

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Topic {
    pub key: &'static str,
    pub title: &'static str,
    /// What it tells you.
    pub meaning: &'static str,
    /// How it is made, in plain words.
    pub method: &'static str,
    pub formula: &'static str,
    /// Where the method was published.
    pub source: &'static str,
    /// What it cannot tell.
    pub limits: &'static str,
}

pub const TOPICS: &[Topic] = &[
    Topic {
        key: "heart-zones",
        title: "Heart-rate zones",
        meaning: "Which heart rates are easy, moderate or hard for you.",
        method: "With a threshold heart rate, zones are shares of it. Otherwise, with a resting heart rate, they are shares of the way from rest to maximum. With neither, they are shares of the maximum. If you do not know your maximum, it is estimated from your age.",
        formula: "maximum = 208 - 0.7 x age; zone limit = rest + share x (maximum - rest), with shares 0.5, 0.6, 0.7, 0.8 and 0.9",
        source: "Tanaka, Monahan, Seals 2001, J Am Coll Cardiol 37:153-156. Karvonen, Kentala, Mustala 1957, Ann Med Exp Biol Fenn 35:307-315. Threshold zones: Friel, The Triathlete's Training Bible.",
        limits: "For about one person in three the estimated maximum is more than ten beats wrong. A measured maximum or a threshold test is much better. Heat, coffee, stress and tiredness move the heart rate. Some medicines lower it, and then these zones do not fit.",
    },
    Topic {
        key: "pace-zones",
        title: "Pace zones",
        meaning: "Which running paces are easy, steady or fast for you.",
        method: "Shares of your threshold pace, the pace that you could just hold for about an hour. It comes from a recent race or from your entry.",
        formula: "zone limit = threshold pace x 1.29, 1.14, 1.06, 1.00, 0.97 and 0.90",
        source: "Friel, The Triathlete's Training Bible. Threshold pace from a race: Daniels and Gilbert 1979, Oxygen Power.",
        limits: "They hold for flat ground and calm weather. After a few months, or after a break, the threshold needs a new race or test.",
    },
    Topic {
        key: "power-zones",
        title: "Power zones",
        meaning: "Seven levels of cycling power, from recovery to sprint.",
        method: "Shares of your threshold power, the power that you could just hold for about an hour. If you do not know it, 95 % of your best 20 minutes is a common estimate.",
        formula: "zone limit = threshold power x 0.56, 0.76, 0.91, 1.06, 1.21 and 1.51",
        source: "Allen and Coggan, Training and Racing with a Power Meter.",
        limits: "The 20 minutes must have been ridden as hard as possible. Power meters differ by a few per cent, so do not mix two of them.",
    },
    Topic {
        key: "intensity-minutes",
        title: "Intensity minutes",
        meaning: "How much of your movement counts for the public health advice of at least 150 minutes a week.",
        method: "Every minute of moderate movement counts once, every vigorous minute counts twice. Heart rate decides. A brisk walk is moderate even when a fit heart stays calm, because of the energy it takes. Without a heart rate your speed on foot or the kind of sport decides, and that is marked.",
        formula: "minutes = moderate + 2 x vigorous; moderate from 40 % and vigorous from 60 % of the heart-rate reserve, or from 64 % and 77 % of the maximum; on foot moderate from 3 times the energy at rest",
        source: "Bull and others 2020, WHO guidelines on physical activity, Br J Sports Med 54:1451-1462. Limits: Garber and others 2011, ACSM position stand, Med Sci Sports Exerc 43:1334-1359.",
        limits: "Strength training lifts the heart rate little and is undercounted. The advice asks for it on two extra days a week.",
    },
    Topic {
        key: "grade-pace",
        title: "Grade-adjusted pace",
        meaning: "The pace on flat ground that would have cost you the same as your pace on the hills.",
        method: "Laboratory measurements say how much energy a metre costs at each slope. Every piece of your way is weighted by that. Slopes are taken over 60 metres, because measured heights waver.",
        formula: "cost = 155.4 i^5 - 30.4 i^4 - 43.3 i^3 + 46.3 i^2 + 19.5 i + 3.6 J per kg and metre, with the slope i; adjusted distance = distance x cost(i) / cost(0)",
        source: "Minetti, Moia, Roi, Susta, Ferretti 2002, J Appl Physiol 93:1039-1046.",
        limits: "The runners were trained and ran on a treadmill. On steep or rough descents most people cannot use the saved energy, so downhill pace looks slower than it felt. Wind and soft ground are not included.",
    },
    Topic {
        key: "best-efforts",
        title: "Best efforts and records",
        meaning: "Your fastest time for a distance, also when it lies inside of a longer run or ride.",
        method: "A window as long as the distance slides over the whole activity. The shortest time counts, stops included. Each activity counts once for each distance.",
        formula: "best time = smallest (time at d + distance - time at d) over all places d",
        source: "Plain arithmetic, no estimate.",
        limits: "Wrong positions can make a piece too fast. Impossible speeds are left out, and you can remove a wrong record. Part of a run is no official race time.",
    },
    Topic {
        key: "power-curve",
        title: "Power curve",
        meaning: "The highest average power that you held for every time from a second to hours.",
        method: "For each length of time a window slides over the seconds of the ride, and the highest mean counts.",
        formula: "best power for t = largest mean of t seconds in a row",
        source: "Allen and Coggan, Training and Racing with a Power Meter.",
        limits: "It shows what you did and not what you could do. Without hard efforts of a length, that part of the curve is too low.",
    },
    Topic {
        key: "effort",
        title: "Effort",
        meaning: "How much an activity asked of you. 100 is one hour as hard as you can hold for an hour.",
        method: "The best source that there is counts, and it is always named: power for rides, else heart rate, else pace, else how hard it felt, else a guess from the sport and the time. With heart rate, each minute counts more the nearer it is to your maximum. Without a resting heart rate, the minutes in five zones are added, each times its number.",
        formula: "heart rate: sum of minutes x r x 0.64 e^(1.92 r) for men, 0.86 e^(1.67 r) for women, with r the share of the heart-rate reserve; zones: minutes x 1 to 5; power and pace: hours x (weighted value / threshold)^2 x 100; feeling: minutes x (1 to 10); sport: hours x (usual MET of the sport / 12)^2 x 100. All are scaled so that an hour at the threshold is 100.",
        source: "Banister 1991, in: Physiological Testing of the High-Performance Athlete. Edwards 1993, The Heart Rate Monitor Book. Allen and Coggan, Training and Racing with a Power Meter. Foster and others 2001, J Strength Cond Res 15:109-115. Ainsworth and others 2011, Compendium of Physical Activities, Med Sci Sports Exerc 43:1575-1581, for the usual MET; that 12 can be held for an hour is our own assumption.",
        limits: "The methods agree roughly and not exactly. A guess from the sport knows nothing of how hard you went: say how it felt, or wear a heart-rate sensor. Strength work and short sprints ask more than the heart rate shows. The score does not compare you with others.",
    },
    Topic {
        key: "drift",
        title: "Heart against pace",
        meaning: "Whether your heart kept in step with your pace or power in a long even session, or had to work more and more for the same.",
        method: "The first ten minutes are left out, as the heart needs them to settle. The rest is cut into two halves. For each, the metres on level ground, or the kilojoules on a ride with a power meter, are divided by the heartbeats. The drift is how much less a heartbeat brought in the second half.",
        formula: "drift = (1 - (way / beats of the second half) / (way / beats of the first half)) x 100 %; at least 35 minutes after the first ten, with an even pace: the standard deviation of the two-minute means is at most 10 % for runs and walks and 20 % for rides",
        source: "Coyle and Gonzalez-Alonso 2001, Exerc Sport Sci Rev 29:88-92, on why the heart rate rises in long exercise. The comparison of two halves is common in endurance coaching; the limits are our own.",
        limits: "Heat, little water, coffee, hills and wind move it as much as your endurance does. A single session says little; several under like conditions say more.",
    },
    Topic {
        key: "repeats",
        title: "Fast parts found",
        meaning: "The fast parts of an interval session, when you recorded it without pressing the lap button.",
        method: "Pace is averaged over ten seconds, for rides power over twenty, and hills are taken out of the pace. All moments are then sorted into a slow and a fast group. Where the two groups lie clearly apart, every stretch in the fast one is a part. They are shown when there are three or more and most are alike in time or in distance. The name takes the usual distance or time that is nearest.",
        formula: "the two groups have the least squares inside them; fast / slow is at least 1.15, for power 1.25; three quarters of the whole spread lie between the groups; a part lasts at least 15 s and is within 12 % of the middle one; at least three quarters of all stretches are alike",
        source: "Lloyd 1982, IEEE Trans Inf Theory 28:129-137, for sorting values into groups. The limits are our own.",
        limits: "Short parts of less than 15 seconds are not found, nor are pyramids, where every part is different. Starts and ends can be off by a few seconds, as satellites need a moment to notice a change of pace. With the lap button or a workout you get the exact parts.",
    },
    Topic {
        key: "heart-rest",
        title: "Heart after the effort",
        meaning: "How many beats per minute your heart rate falls in the first minute after a hard part. A heart that is fit and rested calms down quickly.",
        method: "Every moment is looked at where you had been at work hard for a minute and then went at half the speed or less, or stood still. The heart rate a minute later is taken from the one at that moment, and the largest fall counts.",
        formula: "fall = heart rate at the end of the effort - heart rate 60 s later; an effort is at least 80 % of your maximum heart rate, or 145 bpm when that is not known",
        source: "Cole and others 1999, N Engl J Med 341:1351-1357, for the fall in the first minute. Buchheit 2014, Front Physiol 5:73, on following it from week to week.",
        limits: "Let the recording go on for a minute after you stop, or nothing can be measured. It falls more after a harder effort and when you stand, and less in the heat, so compare like with like. Sensors at the wrist are often late. It is no medical test.",
    },
    Topic {
        key: "weighted-power",
        title: "Weighted power",
        meaning: "The even power that would have been about as tiring as your uneven ride.",
        method: "Power is averaged over 30 seconds, and high values count much more than low ones. The same is done with the grade-adjusted speed of runs.",
        formula: "fourth root of the mean of (30-second mean)^4",
        source: "Allen and Coggan, Training and Racing with a Power Meter.",
        limits: "Made for rides of about 20 minutes and more.",
    },
    Topic {
        key: "fitness",
        title: "Fitness, fatigue and form",
        meaning: "What your training of the last weeks has built up, how tired it leaves you, and how rested you are today.",
        method: "Fitness is an average of your daily effort that fades slowly, fatigue is one that fades fast. Form is fitness less fatigue of the evening before. Looking ahead uses the sessions of your plan.",
        formula: "today = yesterday x e^(-1/T) + effort x (1 - e^(-1/T)), with T = 42 days for fitness and 7 days for fatigue; form = fitness - fatigue",
        source: "Banister, Calvert, Savage, Bach 1975, Aust J Sports Med 7:57-61. Morton, Fitz-Clarke, Banister 1990, J Appl Physiol 69:1171-1177.",
        limits: "The two times are usual values and not yours. The first six weeks are too low, because older training is not known. Sleep, illness and stress are not in it. It says how much you trained and not how fast you are.",
    },
    Topic {
        key: "load-balance",
        title: "This week against your usual week",
        meaning: "Whether you do less, the same or clearly more than you are used to.",
        method: "The effort of the last seven days is compared with your mean week of the last four. With four days of training or more it also says whether these days differ: from a ratio of 1.5 on they are rather alike, from 2 on hardly different.",
        formula: "ratio = effort of 7 days / (effort of 28 days / 4); sameness = mean effort of the 7 days / their standard deviation",
        source: "Idea of comparing short and long load: Gabbett 2016, Br J Sports Med 50:273-280. Why it must not be used to predict injuries: Impellizzeri and others 2020, Int J Sports Physiol Perform 15:907-913. Days that are alike: Foster 1998, Med Sci Sports Exerc 30:1164-1168; the limit of 1.5 is our own.",
        limits: "It is a mirror and no forecast. A high value does not mean that you will get hurt, and a low one does not protect you.",
    },
    Topic {
        key: "race-times",
        title: "Race predictions",
        meaning: "What a flat race could take you today, as a range.",
        method: "Your best efforts of the last 90 days, from 1500 m on, are turned into times for other distances by two formulas. The effort that promises the most leads. The range gets wider the further its distance is from the race.",
        formula: "t2 = t1 x (d2 / d1)^1.06; and VO2 = -4.60 + 0.182258 v + 0.000104 v^2, held share = 0.8 + 0.1894393 e^(-0.012778 t) + 0.2989558 e^(-0.1932605 t), with v in metres per minute and t in minutes",
        source: "Riegel 1981, Am Sci 69:285-290. Daniels and Gilbert 1979, Oxygen Power. Marathon: Vickers and Vertosick 2016, BMC Sports Sci Med Rehabil 8:26.",
        limits: "Efforts in training are rarely all you have, so the truth may be faster. A long race also needs long runs: for most people the marathon is slower than such formulas say. Hills, heat and wind are not included.",
    },
    Topic {
        key: "vo2-max",
        title: "VO₂ max estimate",
        meaning: "How much oxygen your body can use at most, a common measure of endurance.",
        method: "In steady parts of outdoor runs, the pace gives the oxygen that running needs, and the heart rate gives the share of your reserve that you used. Together they give the maximum. The middle value of the runs of six weeks is shown, from two runs on.",
        formula: "VO2 = 0.2 x speed + 3.5 ml per kg and minute, with the speed in metres per minute; VO2 max = (VO2 - 3.5) / share of the heart-rate reserve + 3.5",
        source: "ACSM's Guidelines for Exercise Testing and Prescription (running equation). Swain and Leutholtz 1997, Med Sci Sports Exerc 29:410-414.",
        limits: "An estimate that can easily be off by 10 to 15 %. Runners who move economically get values that are too high. A wrong maximum heart rate moves it a lot. Only a test with a breathing mask measures it.",
    },
    Topic {
        key: "vo2-standing",
        title: "VO₂ max among others",
        meaning: "How your estimate stands among people of your sex and age.",
        method: "The value is looked up in a published table of treadmill tests with measured oxygen, and values in between are filled in evenly.",
        formula: "percentile by ten years of age and sex, from 5 to 95",
        source: "Kaminsky, Arena, Myers 2015, Mayo Clin Proc 90:1515-1523 (FRIEND registry), table 3.",
        limits: "The people were tested in the United States and are not a sample of everybody. The table has ages from 20 to 79 and only women and men. Your value is an estimate, theirs were measured.",
    },
    Topic {
        key: "strengths",
        title: "Sprint, attack, climb and long effort",
        meaning: "Which lengths of effort you are best at on a bike.",
        method: "Your best power over 5 seconds, 1 minute, 5 minutes and 20 minutes is divided by your weight and held against the best riders in the world. An hour is taken as 95 % of 20 minutes.",
        formula: "share = watts for each kg / (women: 19.42, 9.29, 6.61, 5.69; men: 24.04, 11.50, 7.60, 6.40)",
        source: "Allen and Coggan, Training and Racing with a Power Meter, table of power profiles.",
        limits: "It needs a power meter and an all-out effort at each length. A length that you never rode hard looks weak.",
    },
    Topic {
        key: "critical",
        title: "Critical speed and critical power",
        meaning: "The highest speed or power that you can hold for long, and the small store that you can spend above it.",
        method: "Your best efforts between 2 and 20 minutes are put on a line of distance or work against time. How steep it is gives the speed or power, where it starts gives the store.",
        formula: "distance = critical speed x time + store; work = critical power x time + store",
        source: "Monod and Scherrer 1965, Ergonomics 8:329-338. Jones and others 2010, Med Sci Sports Exerc 42:1876-1890.",
        limits: "It needs at least three hard efforts of different length. When they were not all out or do not fit a line, nothing is shown. It can be held for about 30 to 60 minutes and not for ever.",
    },
    Topic {
        key: "same-course",
        title: "Same course",
        meaning: "Your outings on one course side by side, so that you can see how you change.",
        method: "Two outings belong together when length, start, end, direction and shape agree. 48 places along the way are compared.",
        formula: "mean distance of the places below 80 m + 0.5 % of the length, lengths within 6 %",
        source: "Our own rule.",
        limits: "Wind, heat and company change times too. A trend needs at least three outings, better ten.",
    },
    Topic {
        key: "climbs",
        title: "Climbs",
        meaning: "The climbs of an activity and how demanding they are, from level 1 to 5.",
        method: "A climb has at least 20 m of height and 2 % of slope. It ends when more than a tenth of the height is lost again. Steep climbs count more than long ones.",
        formula: "score = kilometres x (slope in %)^2, with limits at 30, 100, 250 and 500",
        source: "Our own rule. It is not the scale of any race or product.",
        limits: "Heights from satellites are rough, those from an air-pressure sensor are better.",
    },
    Topic {
        key: "ride-power",
        title: "Power without a meter",
        meaning: "About how many watts a ride took on average.",
        method: "Every 100 m of the way the forces are added up: weight on the slope, rolling, air and the loss in the chain. Rolling downhill counts as 0.",
        formula: "W = ((kg + 10) x 9.81 x (slope + 0.005) + 0.5 x 1.225 x 0.35 x v^2) x v / 0.975",
        source: "Martin and others 1998, J Appl Biomech 14:276-291.",
        limits: "Wind, other riders in front, the road, the position and the bike are not known. It can easily be a quarter off, so it counts for no record, zone or effort.",
    },
    Topic {
        key: "energy",
        title: "Energy used",
        meaning: "About how many kilocalories an activity took.",
        method: "With heart rate and age by a formula from laboratory tests, on foot by speed and weight (running costs more than walking from about 80 m a minute on), otherwise by a table for the kind of sport.",
        formula: "men: kJ per minute = -55.0969 + 0.6309 x heart rate + 0.1988 x kg + 0.2017 x age; women: -20.4022 + 0.4472 x heart rate - 0.1263 x kg + 0.074 x age",
        source: "Keytel and others 2005, J Sports Sci 23:289-297. ACSM's Guidelines for Exercise Testing and Prescription. Ainsworth and others 2011, Compendium of Physical Activities, Med Sci Sports Exerc 43:1575-1581.",
        limits: "An estimate that is often 20 % off for one person. Do not eat by it to the last calorie.",
    },
    Topic {
        key: "plans",
        title: "Training plans",
        meaning: "Sessions with dates that lead from where you are to your goal.",
        method: "The plan starts from your last four weeks. A week has at most about a tenth more than the biggest one before. Every fourth week is lighter. At least about 80 % of the time is easy, with no more than two hard sessions a week and an easy day or a rest between them. Before an event the amount falls and the pace stays.",
        formula: "week = start x growth^n, growth at most 1.10; lighter week = 72 %; last weeks before a marathon = 78, 60 and 45 %",
        source: "Easy share: Seiler 2010, Int J Sports Physiol Perform 5:276-291. Taper: Bosquet and others 2007, Med Sci Sports Exerc 39:1358-1365. Paces: Daniels and Gilbert 1979.",
        limits: "Growing by a tenth is a careful habit and no law. In a trial with beginners it did not lower the number of injuries (Buist and others 2008, Am J Sports Med 36:33-39). The plan does not know your body. When something hurts, stop, and see a doctor when it stays.",
    },
    Topic {
        key: "plan-changes",
        title: "Changes to a plan",
        meaning: "Why a session was moved, made lighter or left out.",
        method: "A missed long or hard session moves when its week has room, and is let go when not. Nothing is done twice. On a day with sore legs or low readiness, hard becomes easy or moves. On a trip, long and hard sessions go to a day at home when the week has one, and become short and easy when not. When you are ill, three days are free and a gentle week follows. After a week or more away, the next two weeks start lower.",
        formula: "after 7, 14 and 28 days away: 80, 60 and 50 % in the first week; after an illness 70 %",
        source: "Our own rules, on the careful side.",
        limits: "The rules see only what was recorded or entered. An activity counts for the session of its day, or of a day next to it. On the page of the session you can choose another one.",
    },
    Topic {
        key: "suggestions",
        title: "Suggestions of the day and the week",
        meaning: "What would do you good today, and how much effort this week should hold.",
        method: "The usual week is the average effort of your last three full weeks. What you want sets the share of it. With a plan, the minutes of its week count, at the effort that a minute has cost you in the last six weeks. Low readiness and sore legs lower both numbers. The day is easy after a hard day, after a long break and when the last seven days were much more than usual. After six active days in a row it is free. A harder day needs two calm days before it and room in the week.",
        formula: "active 80 to 110 %, fitter 100 to 120 %, event 95 to 115 %, recovery 40 to 65 % of the usual week; low readiness: 80 and 85 % of that; plan: planned minutes x effort for a minute, 90 to 110 %; hard day: more than 1.3 times a usual active day",
        source: "Our own rules, on the careful side. That most training should be easy follows Seiler, International Journal of Sports Physiology and Performance 5, 2010.",
        limits: "The rules see only what was recorded or entered. How you feel counts more than a number.",
    },
];

pub fn topic(key: &str) -> Option<&'static Topic> {
    TOPICS.iter().find(|t| t.key == key)
}

/// All topics as a page.
pub fn page() -> String {
    let mut out = String::new();
    for t in TOPICS {
        out.push_str(&format!(
            "### {}\n\n{}\n\n**How.** {}\n\n**Formula.** `{}`\n\n**Source.** {}\n\n**Limits.** {}\n\n",
            t.title, t.meaning, t.method, t.formula, t.source, t.limits
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn every_topic_is_complete() {
        assert_eq!(TOPICS.iter().map(|t| t.key).collect::<BTreeSet<_>>().len(), TOPICS.len());
        for t in TOPICS {
            for text in [t.title, t.meaning, t.method, t.formula, t.source, t.limits] {
                assert!(!text.is_empty() && text.trim() == text, "{}", t.key);
            }
            assert!(t.meaning.ends_with('.') && t.method.ends_with('.') && t.limits.ends_with('.'), "{}", t.key);
        }
        assert_eq!(topic("effort").unwrap().title, "Effort");
        assert_eq!(topic("nothing"), None);
    }

    #[test]
    fn the_document_holds_the_same() {
        let doc = include_str!("../../../docs/TRAINING.md").replace("\r\n", "\n");
        assert!(doc.contains(&page()), "put the text of explain::page() into docs/TRAINING.md");
    }
}
