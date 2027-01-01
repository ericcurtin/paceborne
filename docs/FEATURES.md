# Features

This page lists what Paceborne does or will do, part by part, and how far each part is.

## How to read it

**State** says how far Paceborne is:

- **done**: used and checked in the running app. Code alone does not count.
- **partial**: works in the running app, but a named part is missing
- **planned**: can be built, not there yet
- **needs a sensor**: only works with a sensor that phones and common trackers do not give us access to
- **needs other people**: only useful when many people share data
- **not possible**: cannot be offered, with the reason

| State | Features |
|---|---|
| done | 508 |
| partial | 10 |
| planned | 2 |
| needs a sensor | 4 |
| needs other people | 10 |
| not possible | 26 |
| **total** | **560** |

Nothing in Paceborne costs money.

Paceborne is not a medical device. Estimates are labelled as estimates.

## Recording

| Feature | Paceborne | State | Note |
|---|---|---|---|
| Record a run, walk, hike or ride with GPS | Own recorder with filtered GPS that runs with the screen off | done |  |
| Record about 60 other sports | Sport list covering foot, cycle, water, winter, gym, racket and team sports | done | GPS only where it makes sense |
| Wheelchair, handcycle and velomobile as full sports | Same recording, analysis and missions as running | done |  |
| Start, pause, resume, finish and discard | Large buttons, hold to finish | done |  |
| Choose sport from the last one used | Start screen remembers the last sport | done |  |
| Start the last sport with one touch | After three seconds, from Today, by holding the start button, from the widget and the tile | done | Used on Android |
| Auto-pause for runs and rides | By movement and speed, set per sport | done | Switch per sport, tried with the simulated runner |
| Automatic laps by distance or time | Lap every set distance or time | done | By distance or by time |
| Manual lap button | Lap button on the live screen, headset button as an option | done | On the live screen; the headset button as an option |
| Splits per km or mile | Split table and chart | done |  |
| Structured intervals with run and rest parts | Interval builder used by free runs, plans and missions | done |  |
| Move to the next interval by itself or by hand | Setting per workout | done |  |
| Goal for one workout by time, distance, energy or zone minutes | Goal with half-way and finished cues | done | Time, distance, energy or zone minutes |
| Pace target with alerts above, in and below the range | Spoken and vibrating pace guard | done |  |
| Heart-rate zone target with alerts | Zone guard from any connected heart-rate source | done | Used on Android and Linux with a heart-rate strap (a pretended one) |
| Spoken cues for time, distance, pace and splits | Choice of what is said and how often | done | Choice of what is said and how often; heard on a phone |
| Reminder to drink | Every 15 to 45 minutes of a recording: spoken, shown and vibrating | done |  |
| Half-way notice | Cue at half of the time or distance goal | done | Heard in the app |
| Spoken start, pause and stop | Part of the audio cues | done | Part of the audio cues, heard on a phone |
| Live map while recording | Map page of the live screen | done |  |
| Choose and order the values on the live screen | Editable live pages with large digits | done |  |
| Live elevation and climb while recording | Barometer where present, else map height data | done |  |
| Keep the screen on | Setting | done |  |
| Lock the live screen against touches | Hold to unlock | done |  |
| Live values on the lock screen | Ongoing notification on Android, Live Activity on iPhone | done | On Android the notice shows time, distance and pace on the lock screen, and the time in the status bar; the iPhone's Live Activity was seen on the lock screen and beside the camera in a simulator |
| Phone as a second display for a watch workout | Heart rate live from our own watch app | done | The recording runs on the phone; the watch shows it, and starts, pauses and ends it. Used with a pretended watch over Bluetooth |
| Reminder to end a workout after a long stop | Asks after some minutes without movement | done | After 10 minutes without movement the notice asks, buzzing; seen on an Android phone |
| Detect walks, runs and rides without starting a recording | Suggestion from phone movement and from imported exercises | done | Used on Android: a walk and a run found from the steps of the day, kept with one tap. Rides come from imported exercises |
| Confirm, change or refuse a detected activity | Review card with one tap | done |  |
| Minimum time per sport for detection | Setting | done |  |
| Treadmill and indoor runs by step count | Step-based distance with calibration | done | Used on Android: steps felt from the movement of the phone; the distance can be corrected by hand |
| Simulated pace for machines and bikes without sensors | Set a pace, the run and the mission advance with it | done |  |
| Correct indoor distance after the run | Edit distance, stride length learns from it | done | The step length learns from it |
| Pool swim with pool length and lengths | Manual lengths on the phone, automatic from imports | done | Lengths are counted by a tap; automatic counting needs a worn sensor |
| Open-water swim | Import, or phone in a dry bag | done |  |
| Manual entry of an activity | Form with sport, time, distance and effort | done |  |
| Edit title, notes, private notes and sport | Full edit screen | done |  |
| Quick edit right after an upload | Short sheet after saving or import | done | A card with feeling, name and note on the activity after saving or import |
| Crop start and end | Slider on map and chart, to the second; finds standing still or a drive at the ends by itself; original kept | done |  |
| Split one activity into several | Split at any point | done |  |
| Merge several activities | Join parts of one outing | done |  |
| Link a watch recording to the planned workout | Match by time, fix by hand | done | By time, and by hand from the session or the activity |
| Undo an edit or restore a deleted activity | Trash kept for 30 days | done |  |
| Correct distance or height from map data | Recalculate button, original kept | done |  |
| Photos and short videos on an activity | Kept on the device, placed on the map | done |  |
| Photo and video with values drawn on it | Picture export with chosen values | done | On photos and videos, used on a phone system; on Linux videos come out without their sound |
| Tags such as race, long run, commute, workout, recovery, with pet, with child, for a cause | Tags with colours, own tags allowed | done |  |
| Perceived effort from 1 to 10 | Asked at the end, can be skipped | done |  |
| Gear with distance and wear reminder | Shoes and bikes, default per sport, reminder at a set distance | done |  |
| Bike parts tracked separately | Chain, tyres and others under a bike | done |  |
| Weather of the activity | Optional lookup, off by default | done | Off by default; sends a rough place and the hour to open-meteo.com; tried with an imported run |
| Record without a network | Always, nothing depends on a network | done | A recording with no network at all went well |
| Recover a recording after a crash | Every few seconds on disk, continues after restart | done |  |
| Voice control to start, pause and resume | System shortcuts for start, pause and resume | done | Android: start, pause, go on and finish by system shortcuts, used on a phone system. iPhone: links such as `paceborne://pause` for the Shortcuts app, followed in a simulator; not spoken to Siri yet |
| Choose tracking by GPS, steps or simulated pace | One switch on the start screen | done | On the page of pauses, laps and the screen, and in the card "Distance from" before the start |
| Hybrid race and circuit logging by exercise | Stations with time, load, distance and repeats | done |  |

## Sensors and devices

| Feature | Paceborne | State | Note |
|---|---|---|---|
| Heart rate from a Bluetooth chest strap or armband | Standard heart-rate service with beat intervals | done | Used on Android with a pretended sensor; not yet with a real one |
| Heart rate sent live by a tracker or watch | Same standard service, with guided steps | done | Some trackers need a tap for each share |
| Running and cycling speed and cadence sensors | Standard speed and cadence services | done | Used on Android with a pretended sensor; not yet with a real one |
| Cycling power meter | Standard power service | done | Used on Android with a pretended sensor; not yet with a real one |
| Smart trainer and gym machine | Standard fitness machine service with trainer control | done | Used on Android with a pretended sensor; not yet with a real one |
| Heart rate from earphones | Through Apple Health on iPhone | partial | On iPhone with iOS 26, while recording; not tried with real earphones |
| Several sensors at the same time | One list with signal and battery | done | Six at once on Android |
| Reconnect during a workout | By itself, with a visible state | done | Shows "Searching", comes back by itself and sets the trainer again |
| Send heart rate to gym machines | Phone passes on the measured heart rate | done | Used on Android with a pretended treadmill. Off until you switch it on |
| Bluetooth body scale | Standard weight and body composition services | done | Used on Android with a pretended sensor; not yet with a real one. Closed scales only through Health Connect or Apple Health |
| Blood-pressure cuff | Standard blood-pressure service | done | Used on Android with a pretended sensor; not yet with a real one |
| Blood-glucose meter | Standard glucose service | done | Used on Android with a pretended sensor; not yet with a real one |
| Pulse oximeter | Standard oximeter service | done | Used on Android with a pretended sensor; not yet with a real one |
| Thermometer | Standard thermometer service | done | Used on Android with a pretended sensor; not yet with a real one |
| Phone as the step counter | Step sensor of the phone | partial | On Android all day, read every quarter of an hour without a service that runs, and while recording with the step sensor or, without one, from the movement sensor. Some phones count only while an app that listens is alive. Tried on a virtual phone that pretends to have a step sensor, with the app closed and after a restart, not yet with a real one |
| Pulse from the finger on the camera | Measured on the device, labelled as an estimate | done | An estimate, no number when unsure. Tried with made-up pictures of a finger; on an Android device the page works, but no real finger was tried yet |
| Breathing rate from the front camera | Chest movement, labelled as an estimate | done | An estimate, no number when unsure. Tried with made-up pictures of a chest; no real chest was tried yet |
| Several devices with automatic choice | Order of sources per value, overlaps never counted twice | done | Joined by quarters of an hour; the order can be set for all values or for one kind |
| See which source a number came from | Source line on every value | done |  |
| Last sync time per source | Status page for all sources | done | Health, Sources: the newest value of each source |
| Set up, update and sync the tracker itself | The maker's app stays installed for this | not possible | The link between a tracker and its app is mostly closed and encrypted |
| Clock faces, apps and settings on the tracker | None | not possible | Only the maker's app can change them |
| Phone messages, calls and quick replies on the tracker | None on closed trackers, alerts in our own watch app | not possible | No public way to send to the tracker |
| Contactless payment and transit cards | None | not possible | Needs contracts with banks and a secure chip |
| Voice assistant on the wrist | None | not possible | Closed system function of the watch |
| Find the phone from the tracker | None | not possible | Closed function of the tracker |
| Music control on the tracker | Works with our audio when the tracker sends standard media keys | done | On Android: a tracker that sends the usual media keys stops our music, lets it go on and takes the next song, or does laps and pauses, as you choose. Used on a phone system |
| Gym equipment list by brand | Table of device families and test state | done | See DEVICES.md |

## Training analysis

| Feature | Paceborne | State | Note |
|---|---|---|---|
| Summary with distance, time, pace, energy, climb and heart rate | One clear summary page | done |  |
| Moving time and elapsed time | Both shown, races use elapsed time | done |  |
| Charts of pace, height, heart rate, cadence and power | Linked charts with one cursor | done |  |
| Average and best pace or speed | Per activity and lap | done |  |
| Grade-adjusted pace | From a published energy-cost curve | done | "Pace on level ground" on the page of an activity |
| Pace zones from a recent race | Zones from race time or time trial | done |  |
| Heart-rate zones by age, measured maximum or own limits | Several public methods, or own values | done |  |
| Separate heart-rate zones for runs and rides | Zones per sport | done | Own highest and threshold heart rate for rides |
| Time in each zone | Bars per activity, week and month | done | Per activity, by week and by month |
| Route coloured by pace, heart rate or height | Colour choice on the map | done |  |
| Lap and workout analysis | Bars per lap with target against actual | done |  |
| Intervals found without the lap button | Fast parts with time, pace, rest and how even they were | done | By pace for runs, by power for rides |
| Race view with split bars and projected finish | Own view when tagged as a race | done |  |
| Race by a plan that knows the hills | Live gap to an even-effort plan on a route, with the time at the end | done |  |
| Cadence and stride length | From phone, sensor or import | done | Cadence and step length on the page of an activity |
| Ground contact time, vertical movement and ratio | Shown when a sensor or file has them | needs a sensor | A phone in a pocket cannot measure this well |
| Form compared with your own range | Personal range after ten runs | needs a sensor | Same sensors as above |
| Estimated power for rides without a meter | Physical model with weight, speed and slope | done | Labelled as an estimate |
| Power curve and comparison of periods | Best average power for every duration | done |  |
| Threshold power entry and estimate | Entry, 20-minute test, estimate | done |  |
| Seven power zones | Zones from threshold power | done |  |
| Weighted power, intensity and total work | Public formulas with own names | done |  |
| Strengths in sprint, attack and climb power | Profile against published power tables | done | Power against published tables, for rides with a power meter |
| Speed of climbing in metres per hour | Shown on climbs | done |  |
| Climb detection and category | Climbs found from height data, open rule | done |  |
| Effort score per activity | Training impulse from heart rate, or perceived effort | done |  |
| Heart rate against pace over a long session | Two halves compared, metres or kilojoules for each heartbeat | done | For long even sessions, beside the ones before |
| Heart after the effort | Fall of the heart rate in the first minute, beside earlier outings | done |  |
| Effort for the week with a suggested range | Week band from the last weeks | done |  |
| Weekly load target that follows readiness and plan | Target with reason shown | done |  |
| Training state: too little, keeping, improving, too much | From seven days against four weeks | done | Described as a trend, not as injury risk |
| Hard and easy days in a week | Says when the days are all alike | done |  |
| Fitness, fatigue and form over time | Public impulse-response model | done |  |
| Best efforts by distance for running | From 400 m to 50 km, all time and per year | done | All time and by year |
| Best efforts for cycling | Longest, highest, fastest and strongest | done |  |
| Edit or remove a wrong best effort | Correct or exclude | done |  |
| Race results entered by hand as records | Official times beside measured ones | done |  |
| Predicted times for 5 km, 10 km, half and marathon | Public race-time formula with a range | done |  |
| Predictions over time | Trend chart | done |  |
| VO₂ max estimate from outdoor runs | From pace and heart rate, with method shown | done |  |
| VO2 max from the tracker | Read from Health Connect or an online connection | done |  |
| Fitness level for age and sex | Published reference table | done |  |
| Repeated routes grouped and compared | Same route found by shape, trend chart | done | Times on the same course, a chart of the speed and the trend in words |
| Training log by week with filters | Calendar of circles by size and sport | done |  |
| Find an activity | By words of its name or note, tag, sport, gear, month or day, with the newest, longest or fastest first | done |  |
| Totals by week, month, year and all time | Progress page with comparison of periods | done |  |
| Compare any two periods | Date range against date range | done |  |
| Text summary of an activity | Written on the device by clear rules | done |  |
| Questions about your own training | Part of the coach | done |  |
| Energy used per activity | Published energy tables, heart rate when there | done | Labelled as an estimate |
| Carbon saved on commutes | Public emission factor | done |  |
| Top results of an activity | Three best facts of the outing | done |  |
| Muscle map of a strength workout | Drawn figure shaded by sets | done | Drawn figure shaded by sets |
| Lifted volume, sets and best lifts | Strength history per exercise | done |  |
| Recorded activity played back on the map | Animated line with chart | done |  |

## Training plans

| Feature | Paceborne | State | Note |
|---|---|---|---|
| Beginner plan to a first 5 km | Eight-week plan, with or without the story | done |  |
| Plans for 5 km, 10 km, half and marathon | Plans by goal, level and days per week | done |  |
| Cycling plans by weekly hours | Four-week blocks by type of effort | done |  |
| Weekly plan from goals, time and equipment | Plan made by open rules on the device | done |  |
| Plan adapts to missed days, travel and tiredness | Moves or lowers sessions and says why | done | Illness, soreness, missed days and trips |
| Change one workout: longer, easier, other equipment | Quick changes on each session | done | Easier, shorter, longer or another day; other equipment is not asked |
| Recovery, keep and build weeks | Phase shown in the plan | done |  |
| Workout suggestions for the day | Easier, steady, harder or something else | done |  |
| Set a focus: fitter, active, event or recovery | Focus steers suggestions | done |  |
| Workout with warm-up, main part and cool-down | All plan sessions have the three parts | done |  |
| Custom workout builder | Editor for run, ride and strength | done |  |
| Repeat blocks and circuits | Groups with a repeat count | done |  |
| Save favourite workouts | Saved list | done |  |
| Follow a workout step by step on phone and watch | Phone first, watch with our own app | done | On the phone and with our own watch app. Used with a pretended watch over Bluetooth |
| Plan sessions combined with story missions | Any plan session can carry a mission | done |  |
| Leave or restart a plan | At any time, history kept | done |  |
| Send workouts to other devices | Workout files for export | done | As a workout file for a watch or a bike computer |
| Plan in the calendar of the phone | A calendar file of the sessions to come | done | A newer file moves what has changed |
| Race day pacing plan | Splits by course profile and goal | done |  |

## Maps and routes

| Feature | Paceborne | State | Note |
|---|---|---|---|
| Street, outdoor, dark, satellite and winter maps | Own street, outdoor and dark style from open data | done | Own street, outdoor, dark and winter style from open data; satellite from open pictures of 2017 |
| Satellite images | Only where an open source allows it | done | Open pictures of 2017, 10 m for each point; newer free ones may not be used freely |
| Full-screen map | On all map views | done |  |
| Slope, aspect and avalanche slope layers | Drawn from open height data | done | No avalanche forecast, says so |
| Points such as water, toilets, cafes and bike shops | From OpenStreetMap | done | From close up on the map, with their names; seen in Dublin |
| Create a route on the map | Tap points, joined along paths on the device | done |  |
| Draw a route by hand | Free line, with or without snapping | done | Drawn with a finger, fitted to the ways or as a free line |
| Route choice by surface, climb and directness | Preferences for the router | done |  |
| Suggested round trips by distance and climb | Made on the device from paths | done | Not based on other people's data |
| Suggested routes by popularity | Own past routes first, server heatmap when used | needs other people | Popularity needs many users |
| Surface of a route | From OpenStreetMap tags | done | Unknown parts are shown as unknown |
| Difficulty of a route | From distance, climb and path grade | done | Distance, climb and the grade of the paths where OpenStreetMap has one |
| Usual time for a route | From your own pace on such ground | done |  |
| Best time of day and season of a trail | None without many users | needs other people |  |
| Trail network pages | Trails near you from open data | done | Named trails of the map near you, each with length, ground and climb, and kept as a route |
| Way points with name and note | On route, spoken when reached | done | With a vibration when reached; the phone's own speech says the name and the note |
| Copy, edit, name and star routes | Route library | done |  |
| Turn cues by voice | Spoken and vibrating turn cues | done | The sign on the screen, a vibration and the spoken turn, before it and at it |
| Off-route warning | Warning and way back | done |  |
| Follow a route while recording | Line, distance left, climb left | done |  |
| Maps and routes offline | Region packs and routes saved on the phone | done | Any area, or the map along a route; tried without a connection. No ready packs of whole countries |
| Driving directions to the start | Opens the navigation app of the phone | done | The navigation app of the phone gets the place of a route's start; without one the browser opens on openstreetmap.org |
| Personal heatmap with colour and filter | Drawn on the device | done |  |
| Photos on the personal heatmap | Photo points on the map | done | Points for the photos with a place, on the map of where you have been |
| Heatmap of all users | Shared heatmap of one server with a minimum number of people | needs other people |  |
| Heatmap of the last seven days and at night | Same server data with time filter | needs other people |  |
| 3D terrain map | Terrain view drawn from open height data | done | Drawn on the device from the open height data of a map area; turn it, tip it, with your way on it |
| Flight over a route or activity | 3D-style flight with controls | done |  |
| Route from a file or from an activity | GPX, TCX and FIT in | done |  |
| Ready routes to load | A list of routes on the project's releases | done | Loaded only when you ask, then kept with your own routes and usable without a connection |
| Save the route of somebody's activity | From a file or our server | done | From the page of a friend's activity, or from a file |
| Send routes to a bike computer or watch | GPX, TCX and FIT course files | partial | GPX, TCX and FIT files; direct sending needs contracts with makers |
| Print or embed a route | Picture and printable page | done | A page to print and one file for a website, which leaves out private places |
| Name of the start place | Looked up from the offline map | done |  |
| Maps on the tracker | None | not possible | Closed function of the watch |
| Run to a chosen place as a mission | Mission lasts as long as the way there | done | The parts are spread over the chosen route, and the story ends where you arrive |
| Out-and-back and turn-round hint | Cue to turn for a wanted distance | done | Sign on the live screen, voice and vibration at half of a wanted distance or time |

## Segments

| Feature | Paceborne | State | Note |
|---|---|---|---|
| Own segments cut from an activity | Cut on the map, private or shared | done |  |
| Find segments near a place | Own, imported and server segments on the map | done | Own segments on one map; none from a server |
| Filter segments by length, climb and surface | Filters in the list | done | By length, by flat or hilly, and by paved or unpaved ground from the map |
| Star a segment | Starred ones come first when live | done |  |
| All own times on a segment with best three | History and trend on the device | done |  |
| Leaderboard with first ten | On our server, or by exchange of files | done | On a server |
| Full leaderboard with filters by date, sex, age, weight, club and followed people | Same filters on the server | done | Only a weight group is sent, never the weight |
| Best of all time on a segment | Course record of one server | done |  |
| Most visits in 90 days | Regular of the segment | done | From two visits on, shown on the page of a shared segment |
| Live segment with time ahead or behind | Against own best, last time or a chosen person | done | Against the own best, the last time or a person with a time you enter |
| Chime or voice at start, half and end of a segment | Part of the audio cues | done | Heard on Android: start, half-way with the time behind, and the time at the end |
| Two efforts compared on map and chart | Own efforts or shared ones | done |  |
| Segment goal | Target time | done |  |
| Why a segment did not match | Shows the part that is off | done | In words, and drawn with a ring where the way leaves the segment |
| Mark a segment as dangerous | No times and no live mode there | done |  |
| Report a false activity | Report and review by the server owner | done | The owner of the server can look at it, keep it or hide it |
| Automatic check for car or e-bike data | Speed and sport check before ranking | done | Times that nobody can run or ride are left out of the ranking; slight help of a motor is not found |
| Reviewed segments on well-known roads | None | needs other people | Needs local experts and many users |
| Jersey for professionals in big races | None | not possible | Depends on professional riders |
| Segments on other makers' devices | None | not possible | Needs contracts with makers, our own live segments work on the phone |

## Social and server

| Feature | Paceborne | State | Note |
|---|---|---|---|
| Profile with picture, text and totals | On our own server, off by default | done |  |
| Follow people with approval | Requests and followers | done |  |
| Friends list | Mutual following | done |  |
| Activity feed | In order of time | done |  |
| Cheers | One tap | done |  |
| Comments and mentions | With delete and block | done |  |
| Posts with text and pictures | Short posts | done |  |
| Direct and group messages | Text and shared routes | done | Text and routes to one or several people. Private places are left out of a route |
| Weekly leaderboard of friends for steps and load | Steps, distance and effort by choice | done |  |
| Clubs with roles, posts and leaderboard | Clubs on the server | done |  |
| Club events with place, route, pace groups and answers | Events with calendar file | done |  |
| Repeating events and places left | Part of events | done |  |
| Printed or shared event sheet | Picture made on the device | done | The sheet, its text to share and the printed page, which is one sheet of A4 |
| Who came to an event | Match by time and place, with consent | done | Only people who agree are named |
| Club waivers | None | not possible | Legal texts must come from the club |
| Events near you | Public events of the server | needs other people |  |
| Race calendar with registration | Own races by hand, public ones from a server | needs other people | There is no open list of all races |
| Public monthly challenges | Built-in challenges that work alone | done |  |
| Group challenge: most, fastest, longest or shared goal | Made by any user of the server | done |  |
| Outings of several people put together | Grouped by time and path, can be left | done |  |
| Playback of several people on one map | For people who allow it | done |  |
| Invite somebody who does not record | Copy of the activity for a friend | done |  |
| Live location for chosen contacts | Link that ends with the activity | done | A link that ends with the activity. Needs a server and mobile data |
| Live location from a watch | From our own watch app | done | From our own watch app, with a button that the phone must allow first. Ends with the activity. Needs a server and mobile data on the phone |
| Privacy per activity: all, followers, only me | Only me is the default | done |  |
| Hidden start and end and private places | Cut before anything is sent | done |  |
| Hide single values such as heart rate or start time | Per activity and as default | done |  |
| Mute an activity or a person | Both | done |  |
| Block and report | Both, with review by the server owner | done |  |
| Find friends from contacts | Invite by link only | done | Contacts are never uploaded |
| Share a picture of an activity | Cards with map and values | done | The way as a shape or on the map, dark or light, with chosen values |
| Clear sticker for picture stories | Picture with clear background | done | Can be chosen; the clear file itself is not yet tried in another app |
| Embed an activity in a web page | Web page of a public activity on the server | done | Public activities of the server |
| Follow professional athletes | None | needs other people |  |
| Verified accounts | None | not possible | Needs a company that checks identity |
| Family group with view of children | Profiles per person on one device | done | No account for children |
| Community forum | Issue pages of the project | done | Posts and answers in the clubs of your server |
| Discounts and rewards from shops | None | not possible | No advertising and no shops |

## Daily health

| Feature | Paceborne | State | Note |
|---|---|---|---|
| Steps per day and hour | Phone steps joined with imported ones | partial | From the phone's own step sensor, its health store, other apps and trackers, each hour from one source; the step sensor is not yet tried |
| Distance per day | From steps, stride and GPS | done |  |
| Own stride length | Entry or learned from GPS | done | By hand, or learned from positions and from corrected treadmill runs |
| Floors climbed | Barometer of the phone or import | done | From a tracker or another app, and while recording from the phone's own pressure sensor and steps; tried on Android with a pretended staircase |
| Energy used per day | Resting and active parts, labelled estimate | done |  |
| Active minutes | From intensity by public levels | done |  |
| Zone minutes with double count when vigorous | Own weekly intensity minutes after public advice | done | Usually not shared by the app of a tracker, worked out from heart rate |
| Points for intensity from walking speed or heart rate | Same intensity minutes | done |  |
| Weekly goal after public health advice | 150 minutes as start value | done |  |
| Hours with movement | At least 250 steps in an hour, adjustable | done |  |
| Reminder to move | Before the hour ends, with quiet hours | done | Shown on an Android phone at its time |
| Time spent sitting | From hours without movement | done | Hours without movement, how many in a row; not measured in minutes |
| Goals for steps, distance, floors, energy and minutes | Any number of goals | done |  |
| Goals that adapt to you | Suggested from the last weeks | done |  |
| Today page with own choice and order of tiles | Editable tiles | done | The choice is on the health page |
| Charts by day, week, month, quarter and year | Same chart for all values | done | Hours of a day only for movement |
| Personal range for every value | From your own last weeks | done |  |
| Morning summary | Sleep, readiness, plan and weather | done | Sleep, readiness, the plan of the day and the weather |
| Evening summary | Day against goals | done |  |
| Weekly report to print | Report page, can be printed | done |  |
| Exercise days per week | Count and goal | done |  |
| Quick log for all values | One add button | done |  |
| Hand-wash timer | Timer in the tools | done |  |
| Stopwatch and countdown | In the tools | done |  |
| Notes on days and symptoms | Free notes and tags | done |  |
| Signs of an unusual trend | Several values outside the own range | done | No diagnosis, the page says so |
| Comparison with other people of the same age | Published reference tables | done | Resting pulse, VO₂ max and the stages of sleep |
| Daily walking story by steps | Slow story that moves with daily steps | done | 28 parts; 5,000 steps open one, at most one more a day |

## Sleep

| Feature | Paceborne | State | Note |
|---|---|---|---|
| Sleep time and sleep periods | From health store, files or entry | done |  |
| Automatic sleep detection by a tracker | Read from Health Connect | done | Nights with their stages, used on Android through Health Connect with the values of a made-up tracker |
| Sleep estimate with the phone alone | From movement and phone use, labelled estimate | partial | Android only. Tells asleep from awake, not stages, and lying awake and still looks like sleep. Tried on a virtual phone that pretended to lie beside a sleeper for more than three hours, with the screen off; not yet beside a real one |
| Sleep stages | Shown when a tracker provides them | done | The phone alone cannot tell stages |
| Stages compared with age group | Published ranges | done | Deep, REM and awake beside published means for the age |
| Stages compared with the own 30 days | Own average | done |  |
| Sleep score | Own open formula with parts shown | done |  |
| Time to fall asleep | When the source has it | done |  |
| Interruptions and restlessness | When the source has it | done |  |
| Sleep efficiency | Share of time in bed asleep | done |  |
| Heart rate during sleep | Chart below the stages | done |  |
| Naps | Own entries beside the night | done |  |
| Add, edit and delete sleep | Full edit | done |  |
| Sleep goal | Hours per night | done |  |
| Bedtime and wake time targets | With a star for days kept | done |  |
| Regularity of sleep | Spread of times over weeks | done |  |
| Bedtime reminder | Before the target time | done | Notice shown at its time on Android; the lock screen shows no detail |
| Alarm in light sleep | Phone alarm within a window | done | Uses the movement of the phone beside you, with a screen of its own to stop it or sleep nine minutes more; no access to the alarm of a tracker |
| Alarms on the tracker | None | not possible | Closed function of the tracker |
| Snoring and noise | Sound level and snore times on the device | partial | Android only. Sound becomes a few numbers at once and is never stored. The detector was checked with about 30 recordings; it has not yet heard snoring through the microphone of a phone. Decibels are rough |
| Room light and noise during sleep | From phone sensors when beside the bed | done | From the light sensor and the microphone of a phone beside the bed; roughly measured. After Android has restarted the night by itself, light goes on but sound does not |
| Monthly sleep type | Own monthly sleep pattern in plain words | done |  |
| Oxygen through the night | Minute values as a chart, without a verdict | done | From the values that a watch or an oximeter gave; seen with sample data |
| Rating of breathing in the night | None | not possible | Closed model, and a rating could be read as a medical finding |
| Sleep advice | Clear rules with reasons | done |  |
| Sleep sounds and stories | Generated sounds and calm stories | done | Sounds, a spoken session for the evening and four stories; heard on an Android device |
| Sleep from a bedside display | Import only | needs a sensor | Radar in that display |
| Sleep against training, food and mood | Pairs of values with plain wording | done |  |

## Heart and vitals

| Feature | Paceborne | State | Note |
|---|---|---|---|
| Heart rate all day | Chart from Health Connect or Apple Health | done |  |
| Age of the newest values | Each source says how old its newest value is, and a tracker that no longer shares is named | done | Used on Android |
| Resting heart rate and trend | With own range | done |  |
| Heart-rate variability at night | Trend with own range | done | Also the mean of healthy people of the same age |
| Breathing rate at night | Trend with own range | done |  |
| Blood oxygen | From an oximeter, an online connection or entry | done | From an oximeter, another app or by hand |
| Skin temperature change at night | Difference from own normal | done |  |
| Body temperature log | Entry, thermometer or import | done | By hand, from a thermometer or from other apps |
| Notice when a value leaves the own range | Off by default | done | Off by default; notice used on an Android phone |
| High and low heart-rate notice | From data that arrives, with own limits | done | Own limits, off by default; looks at values when they arrive, so it is no alarm; notice used on an Android phone |
| Notice of irregular rhythm | Shows notices the maker made | done | From the health export of the watch's maker; shows what the watch found, we do not analyse rhythm |
| Heart trace with a 30-second reading | Shows readings made on the tracker | done | From the health export of the watch's maker; taking one needs the watch |
| Own analysis for irregular rhythm | None | not possible | A medical function that needs approval |
| Blood-pressure trend from the wrist | None | not possible | Needs raw pulse waves and a closed model |
| Blood-pressure log | Entry, cuff or import with public ranges | done |  |
| Insulin trend from the wrist | None | not possible | Closed model without a public method |
| Loss of pulse alarm | None | not possible | Needs an approved watch function |
| Low oxygen alarm | None | not possible | Needs an approved watch function |
| Readiness score | Own open formula from sleep, variability and resting pulse | done | First value after seven nights |
| Resting pulse by camera with trend | Measured on the device | done | Saved as a resting heart rate and shown over time |
| Report of the heart values for a doctor visit | Printable report | done |  |

## Stress and mindfulness

| Feature | Paceborne | State | Note |
|---|---|---|---|
| Daily stress or resilience level | Own open level from pulse, sleep and load | done |  |
| Body response from skin sweat | None from the tracker | needs a sensor | The reading stays on the tracker |
| Heart-rate check for calm | Before and after a session | done | Lowest and mean pulse ten minutes before and after, from stored readings |
| Mood log | Moods with note and tags | done |  |
| Timeline of mood and body values | One day line | done |  |
| Guided breathing | Several rhythms with moving figure and vibration | done | Moving figure, and vibration on Android |
| Breathing paced by own pulse | With a live heart-rate source | done | With a sensor that sends; five to nine beats for a breath in and out; tried with a made-up pulse |
| Meditation sessions | Own spoken sessions | done | Own spoken sessions, heard on a phone |
| Videos for calm | Sound sessions with drawn scene | done | Drawn moving scenes behind breathing, sounds and silence, also full screen; no films |
| Mindful minutes and days with goal | Counts sessions and imports | done | Sessions made here, those from Apple Health and from Health Connect |
| Rate a session afterwards | Short mood question | done |  |
| Stress advice | Rules with reasons | done |  |
| Journal with prompts | Private text on the device | done |  |

## Food and body

| Feature | Paceborne | State | Note |
|---|---|---|---|
| Food diary by meal | Search, recent and frequent foods | done |  |
| Food database | Open food data, kept offline in part | done | 800 common foods from public tables, no network needed |
| Barcode scan | Camera scan with open food data | done | The live camera page was used on a virtual phone; reading was proven with pictures, a real packet is not yet tried |
| Own foods, meals and recipes | Own library with portions | done |  |
| Food from a photo | Optional through a model you connect | done | Off by default; you see the photo and the whole message before it is sent |
| Food by voice or text | Text rules on the device | done | Typed; speaking uses the keyboard of the phone |
| Energy target and what is left | From goal and energy used | done |  |
| Protein, carbohydrate, fat and fibre targets | Ranges after public advice | done |  |
| More nutrients such as salt and sugar | When the food entry has them | done |  |
| Recipes | Own recipes, simple open ones | done |  |
| Food plan by intensity | Weight goal with safe limits | done | More on days with training, the same over a week; safe limits stay |
| Meal ideas | Suggestions by targets and diet | done |  |
| Water log with goal and quick sizes | Quick buttons and widget | done | Quick buttons, and one tap on the Android widget |
| Water reminder | Optional | done | Notice shown at its time on Android |
| Weight with trend line | Smoothed trend | done |  |
| Body fat, lean mass and body mass index | With the limits of each number | done | Also the fat and the waist for the height, with published bands |
| Weight goal and pace | With safe limits | done |  |
| Several people on one scale | Ask who it was | done | Asks when a weight is far from your last ones; tried with a made-up scale |
| Body measures and photos | Private on the device | done | Photos stay on this device and are covered until you ask for them |
| Food imported from other apps | Through Health Connect and Apple Health | done | With the name of the app they came from; seen with an export of Apple Health and with Health Connect |
| Fasting timer | Simple timer with a safety text | done |  |
| Food against sleep and training | Pairs of values with plain wording | done |  |

## Cycle

| Feature | Paceborne | State | Note |
|---|---|---|---|
| Period log | Calendar with flow | done |  |
| Prediction of the next period | From own cycles, with range | done |  |
| Fertile days and ovulation estimate | Can be switched off, not for birth control | done |  |
| Symptoms, mood and body signs | Own list | done |  |
| Ovulation tests, mucus and bleeding between periods | Log and import | done | By hand, from an export of Apple Health and from Health Connect |
| Birth-control method noted | Changes predictions | done |  |
| Reminder before a period | Hidden wording on the lock screen | done | Notice shown on Android with hidden wording |
| Cycle length and trends | Charts | done |  |
| Cycle against sleep, pulse and temperature | Pairs of values | done | Mean values by part of the cycle, marked when it can be chance |
| Pregnancy mode | Stops predictions, week view | done |  |
| Extra lock for this section | Own lock and separate export choice | done | Own code, and a switch that leaves the cycle out of the archive |

## Medicines and records

| Feature | Paceborne | State | Note |
|---|---|---|---|
| Medicine list with times and reminders | List, reminder, taken or skipped | done | List, taken, skipped and the notice used on Android |
| Medicines shown from clinic records | Joined with your own list | done |  |
| Glucose log with meal time and own range | Entry, meter or import | done | By hand, from a meter or from other apps |
| Share of glucose values in range | Simple count | done |  |
| Records from a clinic | Import of standard health record files | done |  |
| Records straight from clinic systems | None | not possible | Needs contracts with each provider |
| Records through Health Connect | Read with its own permission | done | Used on Android with a test clinic: allergies, conditions, laboratory values and vaccinations, shown before anything is kept |
| Lab values from a paper or PDF | Entry by hand, text reading on the device later | done | From a PDF with text on the device, from a photo with a connected model, or by hand |
| Explanation of a lab value | Range of the lab and a neutral text | done |  |
| Vaccines, allergies, conditions and visits | Simple lists | done |  |
| Emergency card | Page that opens without unlocking the app | done | Opens over the lock screen of an Android phone when switched on, also after a restart; calling needs the phone unlocked. On an iPhone it opens inside the app, and the system's own Medical ID covers the lock screen |
| Questions to prepare for a doctor | List from your own notes and trends | done |  |
| Printable health report | PDF made on the device | done |  |
| Symptom questions by a model | None | not possible | Would be a medical judgement |
| Video visit with a doctor | None | not possible | A medical service |
| Research studies | None | not possible | No data is collected |

## Motivation

| Feature | Paceborne | State | Note |
|---|---|---|---|
| Badges for steps, floors, distance and firsts | Drawn by code, many levels | done |  |
| Badges for finished challenges | Trophy page | done |  |
| Trophies and finds from missions | In base and codex | done |  |
| Weekly streak of activities | With a rest week that does not break it | done |  |
| Daily streaks for goals | With days off | done |  |
| Goals per week, month and year | For all sports and values | done |  |
| Power and segment goals | Target with date | done |  |
| Suggested goals | From the last weeks | done |  |
| Celebration when a goal is reached | Short and quiet, sound optional | done | A short line after the save; a sound can be switched on |
| Challenges against yourself | Beat your own best of a distance | done |  |
| Solo challenges on a journey map | Virtual walks with steps | done |  |
| Group challenges for a day or weekend | With people of your server | done |  |
| Push-up, sit-up and squat programme for 30 days | Three levels | done |  |
| Month in review | Made on the device | done |  |
| Year in review | Made on the device, can be shared | done | With a picture to share |
| Levels and experience points | One level across all parts | done |  |
| Milestones such as the 100th run | Counted for all sports | done |  |
| Reminders to train | At the times you usually train | done | Shown on an Android phone at its time; a tap opens the training page |
| Trophy for total life distance | Part of badges | done |  |
| Comparison with people of similar level | None without a server | needs other people |  |
| Own look for the app symbol | Choice of drawn symbols | done | Five looks. Used on Android; not yet tried on an iPhone |

## Guided workouts

| Feature | Paceborne | State | Note |
|---|---|---|---|
| Library by type | Strength, mobility, yoga, intervals, core, warm-up and stretching | done |  |
| Videos with trainers | Figure drawn by code with voice | done | A figure drawn by code shows each move, the voice explains it, counts and says what comes next |
| Yoga | Flows with voice | done |  |
| Mobility and recovery | Short routines | done |  |
| Runner warm-up, cool-down and injury prevention | Routines linked to runs | done |  |
| Pilates, dance and boxing style | Some routines without partner or equipment | done |  |
| Strength with sets, repeats and load | Log while training | done | Every set is saved at once. If the phone stops the app, the workout waits and goes on at the same exercise |
| Build a strength workout from a move list | Search by muscle and equipment | done |  |
| Rest timer | Between sets, spoken | done | Counts down between sets, says what comes next and how it is done; beeps for the last seconds |
| Last loads shown and next load suggested | Simple progression rule | done |  |
| Swap a move | Same muscle, other equipment | done |  |
| Heart rate during a workout | On screen when connected | done |  |
| Filter by time, level and equipment | Filters | done |  |
| Programmes over several weeks | Four to twelve weeks | done |  |
| Rehabilitation exercises logged | Own sport type with muscle map | done | No treatment advice |
| Workout on a TV | Large view, uses the mirroring of the phone | done |  |
| Story workouts at home without distance | Home missions with body-weight moves | done |  |
| Workout made from one sentence | Rules on the device, better with a connected model | done |  |
| Count repeats with the phone or watch | Motion count for simple moves | done | Accuracy differs by move. The phone counted 14 made-up squats aloud and went on by itself; the watch does not count |

## Coach

| Feature | Paceborne | State | Note |
|---|---|---|---|
| First talk about goals, limits and equipment | Short guided questions | done |  |
| Coach that explains your data | Rules on the device with the numbers used | done |  |
| Free chat | Through any model address you enter | done | Off by default, shows what would be sent |
| Morning, after-workout and evening notes | Short notes, each can be switched off | done | On the coach page, each with its own switch |
| Questions about trends and links | Fixed questions work offline | done |  |
| Answers with charts | Charts from the app itself | done | Columns under the answers of the built-in questions |
| Next step suggested | Session, rest or sleep advice | done |  |
| Remember preferences | List you can read and delete | done |  |
| Tone and length of answers | Setting | done |  |
| Log by talking or typing | Simple sentences understood on the device | done |  |
| Log from pictures and PDF files | Only with a connected model | done | Food and laboratory sheets from a photo with a connected model; PDF files without one |
| Advice that knows weather and place | Weather lookup when allowed | done | With the switch for the weather of the day; only a rough place is sent |
| Questions about health records | Lists and trends only | done | Lists and trends only, no medical advice |
| Help with the app | Help pages with search | done |  |
| Conversation history with delete | On the device | done |  |
| Data open to other assistants | Local interface that is off by default | done | For programs on the same device, read only, with a key; you tick the values |
| Coach with a human trainer | None | not possible | A paid service by people |

## Story running

| Feature | Paceborne | State | Note |
|---|---|---|---|
| Missions as audio episodes with you as the hero | Own world, people and tone | done |  |
| Hundreds of missions in seasons | 40 first, at least 200 later | done | 245 written, in five seasons, side stories, races, intervals and a beginner course, all with voices |
| All missions open | Everything is free | done | Nothing costs anything. Those further on open one after the other |
| Story parts between your own music | Lowers other audio, then gives it back | done | Used on a phone with another player: the music gets quiet for the voices and loud again after them |
| Mission by time or by distance | Any length, parts are spread over it | done |  |
| Any pace, also walking and wheelchair | Uses your own usual pace | done | Seen walking, with a wheelchair and with a run |
| Chases that need a faster pace for a short time | Own rise in per cent, works at walking pace | done |  |
| Choose how many chases and how hard | Off, few, normal, many, and the rise | done | Off, few, normal, many, and the rise |
| Chase by heart rate | Rise in heart rate as an option | done | On or off in the settings |
| Chase by steps indoors | Rise in step rate | done | On or off in the settings |
| Items lost when caught, story goes on | You drop some supplies and carry on | done |  |
| Supplies found on the way | Spoken finds by time or distance | done |  |
| Base that grows with supplies | Own settlement to build | done |  |
| Buildings, upgrades and add-ons | With clear effects | done | Raising a building works; a new building and its effect not yet tried |
| Food, housing, morale and defence | Balanced values | done |  |
| More land for the base | Unlocked by supplies | done | Seven pieces, paid with supplies |
| Start the base again and get supplies back | Button | done |  |
| Buildings open with the story | Tied to missions | done |  |
| Supply missions without a fixed end | Calm missions of any length | done | Seen with a wheelchair and with a run |
| Mission to a chosen place | Needs a route | done | With a saved route |
| Interval missions | Any interval plan with story | done |  |
| Race missions for 5 km, 10 km and longer | Half and full marathon too | done | The story spreads over the distance, or over a route |
| Virtual race events with training missions | Always open, with letters and extras | done | A series of five missions up to the race, with a letter after each |
| Race leaderboard | On a server | needs other people |  |
| Race certificate | Page to print | done |  |
| Beginner programme in story form | Eight weeks, three sessions a week | done |  |
| Drills such as heel lifts, knee lifts and squats in the programme | Shown by the drawn figure before the start | done |  |
| Radio show after a mission | Own presenters, plays until you stop | done | Up to six in a row |
| Radio show on its own | From the story page | done | Plays as a run or by itself; one heard to the end counts |
| Radio that fits time of day and story progress | Clip rules | done |  |
| Several missions in a row | Queue | done | Up to four |
| Repeat a mission | At any time | done |  |
| Codex of finds, people and places | Fills as you go | done |  |
| Letters and messages from people in the story | Opened after missions | done |  |
| Listen again to found recordings | In the codex | done | In the codex, with the moment where a page was found |
| Side missions and holiday specials | Side stories | done | Side stories, and four specials for days of the year. Each can be run at any time |
| Other story worlds such as space, history and fantasy | Own short series after the main story | done | Four short series of their own |
| Choices that change the story | By voice, headset button or pace | done | By a button on the screen, by speeding up, and by one or two presses of the headset button: used on Android |
| Story summary before the next mission | Short recap | done |  |
| Mission list with a short description | With length, and warnings for hard themes | done |  |
| Mission download for offline use | Packs, checked after download | done | Settings, Voices. All missions and the radio. Without a pack, the phone's own voice reads the lines |
| Text of all episodes | Reading view and captions | done |  |
| Epilogue, scripts and other extras | Notes in the codex | done | Notes in the codex after a season, and the text of every mission that you have run |
| Story puzzles and small games | A few in the codex | done |  |
| Mission values such as chases escaped | In the summary | done |  |
| Mission builder with shareable text files | Editor with checks | done |  |
| Talk with the writers | None | not possible | An event with people |
| Safety note about traffic | Once at the start, and no chases near crossings you mark | done |  |
| Shared run of a season with others | Club challenge on a server | done |  |
| Story in other languages | English first | planned | Needs new voices and translation |

## Voices and audio

| Feature | Paceborne | State | Note |
|---|---|---|---|
| Actors for all people in the story | Own voices made with open models | partial | All missions and the radio have voices. Not human actors. Some of them, such as Nuala, Jem, Dilys, Idris, Lowrie, Bee and Doctor Pillai, sound American, and nobody has the Scottish, Irish, Welsh, Indian or Nigerian accent of the script |
| Music from any player | Asks for quiet moments only | done | Works with every player that follows the system's rules for sound; lower it, pause it or mix, as you choose |
| Playlist of own files | Player for files on the device | done | MP3, M4A, AAC, FLAC, OGG and WAV without copy protection |
| Music control during a workout | Buttons on the live screen | done | Stop, go on and the next song, on the live screen |
| Separate volume for story, cues and effects | Three sliders | done | Three sliders, measured in the sound of an Android device |
| Pause on a call or when headphones are pulled | Audio stops, recording goes on | done | After a call the story goes on by itself; after pulled headphones it waits for a touch |
| Pace music matched to steps | Generated beat at step rate | done | Follows the steps, or one fixed beat |
| Effects and own background music | Generated by our own code | done | Made by our own code |
| Voice choice for cues | Several voices | done |  |
| Music service built in | None | not possible | Needs contracts, any player works beside the app |
| Headset button control | Configurable | done | Music, lap or pause; one press pauses, two end the lap, also with the screen off |

## Data in and out

| Feature | Paceborne | State | Note |
|---|---|---|---|
| Import FIT, TCX and GPX | One or many files | done |  |
| Export FIT, TCX and GPX | Per activity and in bulk | done |  |
| Import the account export of a tracker or health app | Knows several forms by their structure, tested with made-up files | done |  |
| Import the account export of an activity service | Activities, photos, gear and routes | done | Activities, photos with their captions, gear and routes |
| Import run logs of story running apps | Files the user can get | done | No documented full export found |
| Health Connect read and write | All types that make sense | done | Android only. Reads 28 kinds, routes included; writes recordings with their route, and weight |
| Apple Health read and write | All types that make sense | done | Activities, steps, heart, sleep and weight are read, recordings with their route and the weight are written. Used in the iPhone simulator, with the values of a second app |
| Online connection to the service of a tracker maker | Optional, you enter the address, the scopes and your own client | done | Off by default. You enter the address, the scopes and your own client. Used with a made-up service on Linux: set up, fetch, sign-in that ran out, end. With a client in test mode a sign-in can be as short as a week |
| Watch a folder for new files | On computers | done |  |
| Bulk import with check for doubles | By time and path | done |  |
| Copy to other services by their own interface | Files and health stores instead | planned | Direct links need contracts with each service |
| Full export in open formats | One archive with readable files | done |  |
| Encrypted backup | To a file or folder you choose | done |  |
| Sync between own devices | Over a folder or your own server | done | Over a folder or your own server, encrypted |
| Web page with your data | Desktop app and own server page | done | One file that works without a network |
| Delete by type and time | In settings | done | Activities, photos, values and the diary by time |
| Units for distance, weight, temperature and glucose | Per value | done | Weight and temperature follow the distance until chosen |

## Privacy

| Feature | Paceborne | State | Note |
|---|---|---|---|
| Use without an account | Always | done |  |
| Everything on the device | Nothing leaves without your choice | done | Used without any network. What goes out, and when, is listed on one page |
| No advertisements | None in any part | done |  |
| See and withdraw permissions | One page with reasons | done | Settings, Permissions and internet |
| Choice about use of data for research and maps | Nothing is collected | done | Nothing is collected; the same page says what goes over the network |
| App lock | Fingerprint, face or code | done | Fingerprint and code used on Android; face not tried |
| Hidden notifications | Neutral text option | done | Neutral words, shown on an Android phone for medicines |
| Hidden places around home | Zones applied to every share and export | done |  |
| Start time and other details hidden | Per share | done |  |
| Delete all | One button with backup offer | done |  |
| Rules for young people | Social parts off for child profiles | done | Under sixteen, by the year of birth: no friends, clubs or messages |
| Signed-in devices and log-in codes | For the own server | done |  |

## Widgets and watches

| Feature | Paceborne | State | Note |
|---|---|---|---|
| Home-screen widgets | Today, next session, week goal and mission | done | Used on Android; the four of the iPhone in a simulator |
| Shortcut from a widget to log water or weight | One-tap log buttons | done | Used on Android |
| Quick settings tile and shortcuts | Start last sport | done | Used on Android |
| Wear OS app | Small app: start, pause, lap and finish, heart rate, chase alerts | done | Used on a system picture of Wear OS 5 with a pretended phone, and the phone with a pretended watch; not on a real watch |
| Apple Watch app | Same small app | partial | Built and seen in the simulator of the watch: start, pause, lap and finish with the phone. It cannot be signed for real watches without a paid account |
| Watch tile and small values on the watch face | After the watch app | done | On Wear OS, seen on its emulator: the tile with the running or the last recording, and its time and distance on the watch face |
| Wrist vibrations for pace and chases | Through our watch app | done | On Wear OS. Not on closed trackers |
| Live segments on the watch | After phone version | done | With our own watch app: seconds ahead or behind and the way left. Used with a pretended watch over Bluetooth |

## Platforms

| Feature | Paceborne | State | Note |
|---|---|---|---|
| Android phone | First and main platform | done | Used on an ARM64 device and an x86_64 one |
| iPhone | Same app | partial | Built for every release and used in the simulator, with widgets and live activity. It cannot be signed for real iPhones without a paid account |
| Tablet layout | Wide layout | done | One to four columns by width, map with a panel beside it |
| Windows | Native app on two processor types | done | Drawn, driven and filmed on GitHub's Windows machines |
| macOS | Native app | done | Drawn, driven and filmed on GitHub's Mac machines |
| Linux | Native app on two processor types | done | Used in a window on both processor types |
| Dark and light look | Both | done |  |
| Screen reader and large text | Labels, 200 % text, contrast | done | Names on all buttons and charts, used with a screen reader on a computer; keyboard use; 200 % text on a phone |
| Reduced motion | Follows the system | done |  |
| Captions for all speech | Text view for missions and workouts | done | Words of missions, calm sessions and the coach |
| Several languages | English, German, Spanish and French, as on the device or chosen in Settings | partial | Every page of the app, with the names of foods and dishes; the food search and described meals understand them too. Missions, the radio, the spoken coach and recorded voices, the report for a doctor, the help on the web and the licences stay English. Before Android 13 and on iPhones the widgets follow the language of the phone. Not yet read by native speakers |
| Help pages | In the app, offline | done |  |
| Choice of notices | Per kind, with quiet hours | done | A switch for each kind, quiet hours and at most so many a day; notices used on Android |
| Test data to try the app | Sample mode with made-up people | done |  |
