# Daily health: what the numbers mean

This page explains every number of the daily health part of Paceborne: what it tells you, how it is made, where the method was published, and what it cannot tell. The app shows the same texts next to the numbers. The numbers of training are in [TRAINING.md](TRAINING.md).

These rules hold for all of them:

- A number that cannot be known is not shown. The app says what is missing and why.
- An estimate is called an estimate.
- Every number names the app or device that it came from.
- When there is too little history for a score, there is no score.

On an iPhone, heart-rate variability from Apple Health is another measure (SDNN) than the one most trackers give on Android (RMSSD). The two are not compared with each other.

Paceborne is not a medical device. It does not find illnesses, and a number in its usual range does not mean that you are healthy. If you feel unwell, or a value worries you, talk to a doctor. In an emergency call the emergency number of your country.

<!-- made by explain::page(), do not edit below -->

## Values and trends

### Several sources of one value

Where a number came from when a phone, a tracker and an app all saw the same day.

**How.** For sums such as steps, the day is cut into quarters of an hour, and in each of them only the most trusted source that saw something counts. For single values the newest of the most trusted source counts. You choose the order of the sources. Values that no living person can have are left out.

**Formula.** `day = sum over 96 quarters of the best source of each quarter`

**Source.** Our own rule.

**Limits.** When two devices saw different parts of the same quarter of an hour, a little is lost. A wrong value that could be true is not noticed.

### Usual for you

The range in which this value lies on most of your days.

**How.** The 28 days before are looked at. The middle value and the usual distance from it make the range, so that single wrong values do not matter. For steps and other sums the range leaves out the lowest and the highest tenth of the days. Seven days are needed, and until there are fourteen the range is called new. When you change your device, only days of the same device are compared.

**Formula.** `range = median - 2 s to median + 2 s, with s = 1.4826 x median of |value - median|; heart-rate variability with logarithms; sums from the 10th to the 90th percentile`

**Source.** Leys and others 2013, J Exp Soc Psychol 49:764-766. Logarithms for heart-rate variability: Plews and others 2013, Sports Med 43:773-781.

**Limits.** Usual does not mean healthy, and unusual does not mean ill. About one ordinary day in twenty lies outside. After a long change the range follows it within four weeks.

### Resting pulse of people of your age

Where the resting pulse of other people of the same age and sex lies.

**How.** The numbers come from a large health survey in the United States from 1999 to 2008. A pulse was counted for half a minute while the person sat quietly. The screen shows the middle, the half of the people around it, and the range of 90 of 100. Without an age nothing is shown, and without a sex the numbers of all people are.

**Formula.** `middle = 50th percentile; half of the people = 25th to 75th; 90 of 100 = 5th to 95th`

**Source.** Ostchega and others 2011, National Health Statistics Reports 41, tables 1 to 3.

**Limits.** Trackers look for the lowest pulse of the night or of the day, so their number is mostly lower than one that was counted while sitting. Compare it only roughly. The people of the survey had no illness and took no medicine that changes the pulse. A place in this table says nothing about your health.

### Variability of people of your age

How much the heart-rate variability of healthy people of your age was, and how far they lay apart.

**How.** 1,906 healthy people rested for five minutes with an ECG. The screen shows the mean of your age and sex, and the standard deviation. Without a sex, both are shown.

**Formula.** `RMSSD = square root of the mean of the squared differences between one beat and the next`

**Source.** Voss and others 2015, PLoS ONE 10:e0118308, tables 5 and 7.

**Limits.** Your number is mostly from the night and from a tracker, theirs from a rest by day and from an ECG. Healthy people differ by a factor of three and more, so a place beside this mean says nothing about your health. Your own weeks tell more.

### Pulse by camera

How often your heart beats in a minute, seen in a fingertip.

**How.** The lamp shines through the fingertip. With each beat more blood comes in and the picture gets a little darker. The camera looks 30 times a second for half a minute, and the app looks for the time after which the brightness repeats itself, in pieces of 10 seconds. Only when at least two thirds of the pieces agree is there a number, their middle value. It becomes part of your resting pulse when you save it.

**Formula.** `pulse = 60 / shift with the highest likeness of the signal with itself, between 0.3 and 1.5 seconds; median over the pieces`

**Source.** Light through the skin: Allen 2007, Physiol Meas 28:R1-R39. The rule of agreement is our own.

**Limits.** An estimate, not the value of a medical device. Cold fingers, pressure and movement spoil it. An uneven heartbeat gives no number or a wrong one, and the app does not look for one. Heart-rate variability is left out, because 30 pictures a second are too few for it.

### Breathing by camera

How often you breathe in a minute, seen in the movement of your chest.

**How.** The app makes every picture of the front camera small and grey at once, and works out how far it moved up or down since the picture before, ten times a second for a minute. In pieces of 30 seconds it looks for the time after which the movement repeats itself. Only when at least two thirds of the pieces agree is there a number.

**Formula.** `shift = sum(slope x change) / sum(slope^2) over the picture; breaths = 60 / time after which the summed shift is most like itself`

**Source.** Movement from the slope of the brightness: Lucas and Kanade 1981, Proc IJCAI 674-679. The rule of agreement is our own.

**Limits.** An estimate, not the value of a medical device. Talking, moving and people behind you spoil it. Who watches their own breath breathes more slowly than usual.

### Averages of weeks, months and years

The mean of a value for each day of a longer time.

**How.** Only days with a value count. The screen says how many there were.

**Formula.** `mean = sum of the daily values / days with a value`

**Source.** Plain arithmetic, no estimate.

**Limits.** When you wear a tracker only on active days, the mean is too high.

### Change over time

How much a value rises or falls in a week, and whether that is more than chance.

**How.** The slope between every two days is worked out, and the middle one counts. The range around it holds the true change in about 95 of 100 cases. Days in a row are alike, so the range is made wider by how alike they are. Only when zero lies outside of the range does the app speak of a change.

**Formula.** `change = median of (v2 - v1) / (t2 - t1) over all pairs; range from the ranks of Kendall's test, its variance times (1 + r) / (1 - r) with r the likeness of neighbours`

**Source.** Theil 1950, Proc K Ned Akad Wet A 53:386-392. Sen 1968, J Am Stat Assoc 63:1379-1389. Likeness of neighbours: Yue and Wang 2004, Water Resour Manag 18:201-218.

**Limits.** It looks for a straight line. A value that went up and down again shows no change. It needs ten days over at least two weeks.

### Two times compared

Whether a value differs between two stretches of time, such as this month and the last.

**How.** The difference of the two means is shown with the range that holds the true difference in about 95 of 100 cases. Only when zero lies outside of the range does the app call it a difference.

**Formula.** `difference +- t x sqrt(s1^2 / n1 + s2^2 / n2)`

**Source.** Welch 1947, Biometrika 34:28-35.

**Limits.** It does not say why. Season, illness and a new device can all be the reason. Days in a row are alike, so it is a little too sure.

### What goes together

Whether one value differs between days with little and with much of another one.

**How.** The days are split at the middle of the first value. The mean of the second value is worked out for each half, at least ten days in each. Several pairs are looked at, so a range that holds the true difference in about 99 of 100 cases is used. Only when zero lies outside of it does the app call it more than chance.

**Formula.** `difference = mean(much) - mean(little), +- t x sqrt(s1^2 / n1 + s2^2 / n2)`

**Source.** Welch 1947, Biometrika 34:28-35. The split at the middle is our own choice, because it is easy to read.

**Limits.** Things that go together need not cause each other. A free day, warm weather or an illness can move both. It is a hint for something to try, not a finding.

## Sleep

### Nights and naps

When you slept, for how long, and how often you were awake.

**How.** The records come from your tracker, a file, your own entry or the phone. Records of one source with less than 90 minutes between them are one night. When several sources saw the same night, the most trusted one counts. A sleep of three hours or more is a night and belongs to the day on which you got up, shorter ones are naps.

**Formula.** `asleep = sum of all stages but awake; efficiency = asleep / time in bed`

**Source.** Plain arithmetic on the records. How far wearables can be trusted: Chinoy and others 2021, Sleep 44:zsaa291.

**Limits.** Wearables find sleep well, but they often take lying still and awake for sleep. Which stage it was is a guess of the device. Without stages the time awake is not known.

### Sleep score

How good a night was, out of 100, for its length, its times and its calm.

**How.** Length against your need gives 45 points, usual times 20, the share of the time in bed asleep 15, calm in between 15, deep and REM sleep 5. Stages weigh little, because devices guess them. When a part is not known, it is named, and the others count for all.

**Formula.** `length: full from the need on, 85 % of the points at 90 % of it, half at 75 %, none at 50 %; times: full up to 20 min from usual, none from 150 min; efficiency: full from 90 %, none at 60 %; calm: full up to 20 min awake and one waking of 5 min, none from 90 min and 7; stages: full from 13 % deep and 18 % REM`

**Source.** Our own weights. What good sleep is: Ohayon and others 2017, Sleep Health 3:6-19. Stages by age: Ohayon and others 2004, Sleep 27:1255-1273.

**Limits.** It is a summary and no finding. How you feel by day says more. Do not lie awake because of a number.

### Stages by age

How much deep sleep, REM sleep and time awake healthy people of your age had in one night.

**How.** The mean of your nights with stages in thirty days stands beside the middle of the group. Both are parts of the time from falling asleep to the last waking, so they are lower than parts of the time asleep.

**Formula.** `part = minutes of the stage / (minutes asleep + minutes awake in between)`

**Source.** Mitterling and others 2015, Sleep 38:867-875, table 2: 100 healthy people from 19 to 77 years, one night each in a sleep laboratory.

**Limits.** About twenty people in each group, all in one country and in a strange bed. Healthy people differ a lot. Trackers guess stages from movement and pulse and often miss the time awake, so compare yourself with your own months first.

### Sleep need

How much sleep the app reckons with for you.

**How.** You can set it yourself. Otherwise it is the middle of the public advice for your age.

**Formula.** `18 to 64 years: 7 to 9 h; from 65: 7 to 8 h; 14 to 17: 8 to 10 h; 6 to 13: 9 to 11 h`

**Source.** Hirshkowitz and others 2015, Sleep Health 1:40-43.

**Limits.** People differ. If you wake up rested without an alarm, you had enough, whatever the number says.

### Open sleep

How much sleep is missing from the last two weeks.

**How.** For every night of the last 14, what was missing against your need is added. Longer nights and naps take away from it, at most two hours a day. It never falls below zero. Ten nights must be known.

**Formula.** `open = max(0, open of the day before + need - slept)`

**Source.** Our own sum. Why short nights add up: Van Dongen and others 2003, Sleep 26:117-126.

**Limits.** An estimate. How fast the body really makes up for lost sleep is not well known.

### Regularity

How alike your times of sleep are from one day to the next. 100 means always the same.

**How.** For every five minutes the app looks whether you were in the same state, asleep or awake, 24 hours earlier. Only pairs of nights in a row that are both known count, at least six.

**Formula.** `index = 200 x share of equal moments - 100`

**Source.** Phillips and others 2017, Sci Rep 7:3216. In about 61 000 adults the middle was 81, and half of them had 74 to 86: Windred and others 2024, Sleep 47:zsad253.

**Limits.** Journeys and shift work lower it for good reasons. The numbers of others come from a movement sensor on the wrist and fit yours only roughly.

### Early or late type

The time at which your body would like to sleep, shown as the middle of the night on free days.

**How.** The middle of your sleep on free days is taken, less half of what you sleep longer than usual to catch up. The gap between free and working days is shown too. You say on which days you have to get up. It needs four free and eight working nights.

**Formula.** `middle on free days - 0.5 x (sleep on free days - mean sleep of the week)`

**Source.** Roenneberg, Wirz-Justice, Merrow 2003, J Biol Rhythms 18:80-90. Correction: Roenneberg and others 2004, Curr Biol 14:R1038-R1039. Gap: Wittmann and others 2006, Chronobiol Int 23:497-509.

**Limits.** An estimate. An alarm, children or a party on free days shift it. It changes with age and season.

### Your month of sleep

What most nights of a month were like, in a few words.

**How.** The app takes the middle night of the month for the time asleep and the mean times of going to bed and getting up. A night is long enough when it misses your need by no more than half an hour. It says long enough when two of three nights are, and steady when half of the nights lie within half an hour of the usual time. A month needs ten nights.

**Formula.** `long enough = nights with sleep >= need - 30 min, at least 2 of 3. Steady = middle distance from the usual middle of sleep <= 30 min`

**Source.** Our own rule. The advised length: Hirshkowitz and others 2015, Sleep Health 1:40-43. Why steady times matter: Windred and others 2024, Sleep 47:zsad253.

**Limits.** It describes your nights and is no finding about your health. Nights without a record are missing in it.

### Suggested bedtime

When to put the light out so that you get up rested at the time you chose.

**How.** From the wanted time your need is taken away, and the time that you usually lie awake. When sleep is open, up to half an hour is added. The app never moves you by more than half an hour from your usual time at once.

**Formula.** `bedtime = time to get up - need - usual time awake in bed - min(30 min, open sleep / 7)`

**Source.** Our own rule. Small steps, because the inner clock moves slowly: Roenneberg and others 2003.

**Limits.** Going to bed when you are not sleepy rarely helps. If you often lie awake for long, a doctor can help.

### Sleep from the phone alone

When you probably slept, from a phone on the mattress or beside the bed.

**How.** For every minute the phone measures how much it was moved and whether the screen was used. A published rule for wrist sensors decides whether the minute was sleep: it weighs the four minutes before, the minute itself and the two after. Short still times between long waking ones are taken back. Movement is measured against the quietest third of the same night.

**Formula.** `asleep when 0.001 x (106 a-4 + 54 a-3 + 58 a-2 + 76 a-1 + 230 a0 + 74 a+1 + 67 a+2) < 1`

**Source.** Cole and others 1992, Sleep 15:461-469. Corrections: Webster and others 1982, Sleep 5:389-399. The scale for phones is our own.

**Limits.** Always an estimate. The rule was made for the wrist and not for a phone. Somebody else in the bed moves it too, and lying awake and still looks like sleep. It cannot tell stages.

### Snoring

How long somebody near the phone snored.

**How.** The phone turns the sound into two numbers for every tenth of a second, how loud and how low it is, and forgets the sound at once. Low sounds of 0.3 to 3 seconds that come back every 2 to 10 seconds, at least four in a row, are counted as snoring.

**Formula.** `a snore: 8 dB above the quiet of the room, with at least 45 % of the power between 60 and 800 Hz`

**Source.** Our own rule after the features of Dafna, Tarasiuk, Zigel 2013, PLoS ONE 8:e84139, and Pevernagie and others 2010, Sleep Med Rev 14:131-144.

**Limits.** An estimate. It cannot tell who snored, nor whether somebody stopped breathing. The loudness holds only for this phone in this place. Talk to a doctor if somebody sees your breath stop, or if you are very sleepy by day.

### Alarm in light sleep

An alarm that may ring a little earlier when you sleep lightly.

**How.** In the last minutes before your time, up to 45, the app looks for movement in two of six minutes, for the light stage of a live source, or for a screen in use. When it sees one of them, it rings, and again at your time if nobody answers. Otherwise it rings at your time, always, also without any data.

**Formula.** `ring = movement, light stage or screen inside of the window, else at the set time`

**Source.** Our own rule. Waking from deep sleep makes people drowsy for longer: Tassi and Muzet 2000, Sleep Med Rev 4:341-353.

**Limits.** Whether such alarms help is not well shown. Every early minute costs sleep, so a short window is better.

### Light and noise in the bedroom

How dark and how quiet it was where you slept.

**How.** The light sensor and the microphone of the phone give one value for each minute. Light is their mean over the time asleep. Noise is averaged over its power, as the rules for noise ask, so a short loud sound counts for much. The sound itself is forgotten at once.

**Formula.** `noise = 10 x log10(mean of 10^(dB / 10)); dB = 112.35 + 20 x log10(loudness of the samples, 1 at most)`

**Source.** At most 1 lux at the eye: Brown and others 2022, PLoS Biology 20:e3001571. At most 30 dB on average and 45 dB for single sounds: Guidelines for Community Noise of the World Health Organization, 1999. The scale of the microphone is what the Android compatibility definition asks of makers.

**Limits.** Both are estimates. The advice on light is for the eye and weighs blue light more, a phone measures white light where it lies. Microphones of phones may be off by 3 dB and more, and very quiet rooms drown in their own noise. A phone that lies face down sees no light.

## Readiness and strain

### Readiness

How rested your body looks this morning, out of 100, against what is usual for you.

**How.** Heart-rate variability gives 30 points, sleep 25, resting heart rate 20, recent training 15, breathing rate 5 and skin temperature 5. Each heart value is compared with your own last 28 days. A value as usual gives three quarters of its points. Seven nights are needed, and one of the two heart values. What is missing is named, and the other parts count for all. With less than half of the points known there is no number.

**Formula.** `share of a part = 0 at 2.5 steps on the bad side, 0.45 at 1, 0.75 as usual, 1 at 1 step on the good side, with a step of 1.4826 x median of |value - median|`

**Source.** Our own weights. Variability and resting heart rate as signs of recovery: Buchheit 2014, Front Physiol 5:73, and Plews and others 2013, Sports Med 43:773-781. Training: the fatigue model of Banister, see the training page.

**Limits.** An estimate without a trial behind its weights. It compares you only with yourself. Alcohol, heat, a late meal and a cold move it. When you feel well and the number is low, or the other way round, trust how you feel.

### Several values away from usual

A note that at least three of your night values left your usual range at the same time.

**How.** Resting heart rate, breathing rate and skin temperature above, and variability below the usual range are counted. Three of them in one night, and two in the night before, bring the note.

**Formula.** `note = 3 of 4 values more than 2 steps from the middle, 2 of 4 the night before`

**Source.** Our own rule, after the finding that resting heart rate often rises before a cold is felt: Mishra and others 2020, Nat Biomed Eng 4:1208-1220.

**Limits.** It does not name a reason and misses most illnesses. No note does not mean that you are well. See a doctor when you feel ill.

### Tension through the day

Whether your heart beat faster at rest than is usual for you, as a sign of strain. 50 is as usual.

**How.** Only minutes awake and at rest count: no steps for 20 minutes, no exercise for an hour. Their heart rate is compared with your quiet heart rate of the weeks before, in blocks of a quarter of an hour. The variability of the last night moves the number by at most ten. Seven days with half an hour of rest each are needed.

**Formula.** `value = 50 + 20 x (heart rate - usual) / usual spread, held between 0 and 100`

**Source.** Our own rule. Heart rate, its variability and strain: Kim and others 2018, Psychiatry Investig 15:235-245.

**Limits.** An estimate. Coffee, heat, a meal, a cold, medicines and joy lift the heart rate as worry does. Your own entry of how tense you feel is worth more. The skin sensor of a tracker is not read.

### Mood and stress log

How you felt, in your own words and on a scale from 1 to 5.

**How.** You enter it. The app shows means and which of your tags went together with better or worse days, once there are at least five days with and without a tag.

**Formula.** `difference = mean on days with the tag - mean on days without`

**Source.** Plain arithmetic, no estimate.

**Limits.** Two things that go together need not cause each other. If you feel low for more than two weeks, or life feels too much, talk to a doctor or somebody you trust. In a crisis call the emergency number.

## Movement and energy

### Active minutes

Minutes of the day that count for the public advice of 150 a week.

**How.** Moderate minutes count once, vigorous ones twice. In exercises the training part of the app decides. In the rest of the day the heart rate decides, but only while you walk, because coffee and worry lift it too. A brisk walk is moderate even when a fit heart stays calm. Without a heart rate the number of steps in a minute decides.

**Formula.** `moderate from 40 % and vigorous from 60 % of the heart-rate reserve; by steps: moderate from 100 and vigorous from 130 in a minute`

**Source.** Bull and others 2020, WHO guidelines on physical activity, Br J Sports Med 54:1451-1462. Limits: Garber and others 2011, Med Sci Sports Exerc 43:1334-1359. Steps: Tudor-Locke and others 2018, Br J Sports Med 52:776-788.

**Limits.** An estimate. Riding, swimming and lifting without a recording are not seen. It is our own count and differs from the zone minutes of your tracker, which its maker does not share.

### Hours with movement

In how many hours of your day you walked a little.

**How.** An hour counts from 250 steps on, about two and a half minutes of walking. You choose the hours of the day that are looked at.

**Formula.** `count of hours with 250 steps or more`

**Source.** Our own limit. That long sitting should be broken up: Bull and others 2020, Br J Sports Med 54:1451-1462.

**Limits.** Standing and moving without steps are not seen. Nobody knows the best number.

### Suggested step goal

A number of steps that is a little above what you do now.

**How.** The last nine days are sorted, and the value above six in ten of them is the goal. So it grows when you walk more and falls when life gets in the way. It is never below 2000 or above 12 000.

**Formula.** `goal = 60th percentile of the last 9 days, to the next 250`

**Source.** Adams and others 2013, PLoS ONE 8:e82901. Why more than about 10 000 adds little: Paluch and others 2022, Lancet Public Health 7:e219-e228.

**Limits.** Steps say nothing about how hard it was. After an illness, or with a painful joint, set your own goal.

### Floors climbed

How many floors you went up on foot. One floor is three metres.

**How.** The air pressure falls as you go up. The phone turns it into a height and counts every three metres that you climbed within three minutes with at least seven steps each. Without steps it was a lift or the weather.

**Formula.** `height = 44330 x (1 - (pressure / 1013.25)^0.190263)`

**Source.** International Civil Aviation Organization, Standard Atmosphere, Doc 7488. The rules for steps are our own.

**Limits.** An estimate. It needs a phone with a pressure sensor that you carry. Doors, wind and air conditioning move the pressure too.

### Energy at rest

What your body uses in a day when you only lie still.

**How.** Weight, height, age and sex go into a formula from measurements of 498 people. When you do not give your sex, the middle of both is used.

**Formula.** `10 x kg + 6.25 x cm - 5 x age, + 5 for men, - 161 for women`

**Source.** Mifflin, St Jeor and others 1990, Am J Clin Nutr 51:241-247.

**Limits.** An estimate that is within 10 % for most people and further off for very muscular, very heavy or ill people.

### Energy used in a day

About how many kilocalories you used, at rest, by moving and for digesting.

**How.** Rest, walking outside of exercises, and exercises are added. Digesting takes about a tenth of all. A value of your tracker is shown beside it and not mixed in.

**Formula.** `total = (rest + 0.5 kcal x kg x km walked + exercises above rest) / 0.9; other movement = (MET - 1) x kg x hours`

**Source.** Walking: ACSM's Guidelines for Exercise Testing and Prescription. MET values: Ainsworth and others 2011, Med Sci Sports Exerc 43:1575-1581, and Herrmann and others 2024, J Sport Health Sci 13:6-12. Digesting: Westerterp 2004, Nutr Metab 1:5.

**Limits.** An estimate that is easily 15 % off. Fidgeting, housework and lifting are mostly missing. Do not eat by it to the last calorie.

### Days in a row

How many days or weeks in a row you reached a goal.

**How.** Rest belongs to it: two days in twelve may be free without ending the row. They do not count for it either. For weeks it is one in twelve.

**Formula.** `row ends with the third free day within twelve`

**Source.** Our own rule. One missed day does not harm a habit: Lally and others 2010, Eur J Soc Psychol 40:998-1009.

**Limits.** It is a game. When you are ill, rest.

## Training and calm

### Energy of a workout

About how many kilocalories the exercises took above those of resting.

**How.** Each kind of exercise has a value from a public compendium that says how many times the energy of sitting it takes. The values stand for sessions with short pauses, so up to a minute of pause for each set counts like the set.

**Formula.** `kcal = (MET - 1) x kg x hours`

**Source.** Ainsworth and others 2011, Med Sci Sports Exerc 43:1575-1581.

**Limits.** An estimate. The values are means of groups, and people differ by a third and more. It does not know how hard you worked.

### Weight that you could lift once

A way to compare sets with different weights and repetitions.

**How.** Worked out from sets of up to twelve repetitions, since the rule gets worse with more. A real single lift is taken as it is.

**Formula.** `once = kg x (1 + repetitions / 30)`

**Source.** Epley 1985, Poundage Chart, Boyd Epley Workout, Lincoln, Nebraska.

**Limits.** An estimate that can be off by a tenth. It is no reason to try that weight, least of all alone.

### Heart-rate variability of a quiet minute

How much the time between two heartbeats changes while you sit still.

**How.** The square root of the mean of the squared differences between neighbouring beats (RMSSD). Beats more than a fifth off the one before are left out. A minute is the least, and a chest strap is needed.

**Formula.** `RMSSD = square root of mean((beat - beat before)^2)`

**Source.** Task Force of the European Society of Cardiology and the North American Society of Pacing and Electrophysiology 1996, Circulation 93:1043-1065.

**Limits.** Slow breathing raises it at once, so it can only be compared with values taken in the same way. It is not the value of the night and says nothing about illness.

### Pulse before and after a quiet exercise

Whether your heart beats slower after breathing exercises or meditation than before.

**How.** The mean of all readings in the ten minutes before the exercise beside that of the ten minutes after it. Each side needs two readings, and both have to come from the same source.

**Formula.** `mean of ten minutes before, mean of ten minutes after`

**Source.** Plain arithmetic, no estimate.

**Limits.** Sitting down lowers the pulse as well, with or without an exercise, and so does the evening. What counts is whether it feels good to you.

## Body, food and cycle

### Weight trend

A calm line through weights that jump up and down with water, salt and meals.

**How.** Each new weight moves the line about a tenth of the way after one day, and more after a gap. The change a week is measured over the last four weeks and shown only with its range. The energy for a goal takes 7700 kcal for each kilogram.

**Formula.** `line = line + (weight - line) * (1 - exp(-days / 10))`

**Source.** Smoothing: Brown 1956, Exponential Smoothing for Predicting Demand. Energy: Wishnofsky 1958, Am J Clin Nutr 6:542-546. That real loss gets slower: Hall and others 2011, Lancet 378:826-837.

**Limits.** The 7700 kcal are a rough rule that gets worse the longer it runs. No goal goes faster than 1 kg a week or below the usual band for your height. Talk to a doctor before a big change.

### Body mass index

Weight in relation to height.

**How.** Weight in kilograms is divided by the height in metres twice. The usual band for adults is 18.5 to 25.

**Formula.** `index = kg / (m * m)`

**Source.** World Health Organization 2000, Obesity: preventing and managing the global epidemic, Technical Report Series 894.

**Limits.** It cannot tell fat from muscle and says little about one person. It does not fit children, pregnancy, very muscular or old people. In people with roots in Asia, risks begin at lower values.

### Fat for your height

The fat mass index: how much fat you carry in relation to your height, whatever you weigh with muscle.

**How.** The fat of your last weight with a body fat share, in kilograms, is divided by the height in metres twice. The usual band is 3 to 6 for men and 5 to 9 for women from 20 years. It was set so that at 25 years as many people fall outside of it as outside of the usual band of the body mass index.

**Formula.** `fat index = weight * body fat / 100 / height^2`

**Source.** Kelly and others 2009, PLoS ONE 4:e7038, table 4, from a survey of the people of the United States with X-ray scans.

**Limits.** The bands come from X-ray scans of white people; those of the other groups in the survey were similar. Scales that measure body fat through the feet may be off by several per cent, so the word may be wrong near an edge. Not shown below 20 years or without your sex in the profile.

### Waist for your height

How much you carry around the middle. A tape is enough, and it says more about the heart than the weight alone.

**How.** The last waist you wrote down is divided by your height. For adults, 0.4 to 0.49 is the healthy band. From 0.5 the risk for heart and sugar illness is raised, and from 0.6 it is raised further. The same bands count for women and men, and for people with much muscle.

**Formula.** `ratio = waist / height`

**Source.** National Institute for Health and Care Excellence 2025, guideline NG246, Overweight and obesity management, points 1.9.5 and 1.9.14.

**Limits.** Measure midway between the lowest ribs and the top of the hips, after breathing out. Not shown below 20 years, in a pregnancy, or with a body mass index from 35, where the bands do not count. No diagnosis.

### Suggested amount to drink

About how much to drink in a day.

**How.** The public advice counts the water in food too, which is about a fifth. Without it 1.6 litres remain for women and 2.0 for men. Each hour of exercise adds half a litre. Every drink counts with the water in it, coffee and tea too.

**Formula.** `goal = 1600 ml or 2000 ml + 500 ml * hours of exercise`

**Source.** EFSA 2010, Scientific opinion on dietary reference values for water, EFSA Journal 8(3):1459. Exercise: Sawka and others 2007, Med Sci Sports Exerc 39:377-390.

**Limits.** An estimate. Heat, illness, pregnancy and breast-feeding change it. With a sick heart or sick kidneys, your doctor sets the amount. Too much in a short time is dangerous.

### Aims for food

Energy and nutrients of a day beside public advice.

**How.** Energy comes from the daily energy and your goal for the weight, and never goes below what the body uses at rest or 1200 kcal. Protein begins at 0.83 g for each kilogram, or 1.2 g for people who train. Fat is 20 to 35 % and carbohydrate 45 to 60 % of the energy. For people who train, the energy goes with the training of each day, done or planned, and carbohydrate with its minutes. Over a week that is as much as with the same goal every day. A total says how many foods did not know a value.

**Formula.** `carbohydrate on a day with training: under 45 min 3 to 5 g/kg, about an hour 5 to 7, up to 4 h 6 to 10, more 8 to 12; protein from 0.83 g/kg; fibre from 25 g; free sugar and saturated fat below 10 % of energy each; salt below 5 g`

**Source.** EFSA 2017, Dietary reference values for nutrients, EFSA Supporting Publications e15121. World Health Organization 2020, Healthy diet, fact sheet 394. Training: Thomas and others 2016, Med Sci Sports Exerc 48:543-568.

**Limits.** Labels may be off by a fifth and guesses of an amount by more. Labels give all sugar, not only the added part. In pregnancy, with diabetes or sick kidneys, ask your care team. If counting food worries you, switch it off and talk to a doctor.

### Blood pressure

The mean of what you measured in the last week, with the class of a public guideline.

**How.** The first day is left out when there are more than three, because first readings are often too high. A class is shown from six readings on three days. For values at home, high begins at 135 over 85, and a little raised at 120 over 70.

**Formula.** `mean of the last 7 days without the first day`

**Source.** McEvoy and others 2024, ESC guidelines for elevated blood pressure and hypertension, Eur Heart J 45:3912-4018.

**Limits.** No diagnosis. Only values of a cuff that was checked count, and a wrist sensor is none. See a doctor when the mean is high, and at once with values over 180 or 110 that stay.

### Blood glucose

How many of your values lie in the range that you and your care team chose.

**How.** The shares below, in and above the range are counted. The range is 3.9 to 10.0 mmol/l until you change it. Units change with 1 mmol/l = 18.0182 mg/dl.

**Formula.** `share = values in the range / all values`

**Source.** Battelino and others 2019, Diabetes Care 42:1593-1603.

**Limits.** Single values from a finger say nothing about the time between them. The range is that for adults with diabetes, not for healthy people or in pregnancy. The app never tells you how much insulin to take.

### Glucose management indicator

The long-term value that a laboratory would find on average for the same mean glucose.

**How.** It is made only from a sensor that was worn for at least 70 % of 14 days.

**Formula.** `indicator = 3.31 + 0.02392 * mean glucose in mg/dl`

**Source.** Bergenstal and others 2018, Diabetes Care 41:2275-2280.

**Limits.** An estimate that often differs from the laboratory by half a point or more. It does not replace the blood test.

### Cycle calendar

When the next period is likely, as a range and not as one day.

**How.** The middle one of your last twelve cycles gives the day, and their spread gives the range, wider with few cycles. Two whole cycles are needed. If you ask for it, fertile days are shown: from five days before ovulation to one day after it, with room for error. A positive test or a rise of the temperature by 0.2 degrees over three days moves the estimate.

**Formula.** `next = last start + median length; ovulation = next - 13 days, or the day before the rise`

**Source.** Bull and others 2019, npj Digital Medicine 2:83. Wilcox and others 1995, N Engl J Med 333:1517-1521. Frank-Herrmann and others 2007, Hum Reprod 22:1310-1319. Usual ranges: Munro and others 2018, Int J Gynaecol Obstet 143:393-408.

**Limits.** An estimate. It is no birth control and does not protect from pregnancy. With hormones there is no ovulation to look for. See a doctor when bleeding is very heavy, takes more than 8 days, or stays away for three months.
