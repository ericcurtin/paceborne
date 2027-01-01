# Devices

This page says which devices can bring data into Paceborne, by which route, and how well that has been checked.

Paceborne is not affiliated with, or endorsed by, the makers named here. The names only say what can be connected or imported.

## What the states mean

Each cell has exactly one of these states:

- **tested with the real device**: somebody used the device with a released version. Only this counts as tested.
- **tested with a simulator**: a program that behaves like the device was used
- **should work by the standard**: the code follows the open standard, but it was not tried with this device or a simulator of it
- **planned**: not built yet

A dash means that the route does not exist for this device, or that we know of none.

So far one real device was used: a wrist tracker with heart-rate broadcast, on an Android phone with version 0.1.29. Its live heart rate came over Bluetooth once a second during a recording, and its steps and distance came through Health Connect and were equal to those in the app of the maker. Everything else has not been tried with a real device.

The simulator for Bluetooth is a second program that acts as the sensor, with the open service of its kind. Android connected to it over its own Bluetooth, once also with the screen off and the sensor out of reach for a while. On computers and the iPhone the same code reads the values, but the connection itself has not been tried there.

## Routes

| Route | What it brings | Where it works |
|---|---|---|
| Bluetooth | Live values from an open Bluetooth service, during a workout or a measurement | Android, iPhone, macOS, Windows, Linux |
| Health Connect | All-day values that other apps put into the health store of the phone | Android |
| Apple Health | All-day values that other apps put into the health store of the phone | iPhone |
| File | Activities and account exports: FIT, TCX, GPX and the archives of some makers | all |
| Watch app | Our own small app: live heart rate, start, pause, lap, finish and chase alerts | Wear OS 3 or newer, and Apple Watch with watchOS 9 or newer, which you have to sign yourself |

There is also an optional online connection, for a maker who offers one. It is described below.

## Trackers, watches and rings

| Device family | Bluetooth | Health Connect | Apple Health | File | Watch app | Note |
|---|---|---|---|---|---|---|
| Wrist tracker with heart-rate broadcast, started on the tracker | tested with the real device | tested with the real device | should work by the standard | should work by the standard | - | Reference device, see below. Through Health Connect only steps and distance were compared |
| Wrist tracker with heart-rate broadcast, started in the maker's app or during a workout | tested with a simulator | should work by the standard | should work by the standard | should work by the standard | - | |
| Wrist tracker without broadcast, whose app shares with Health Connect | - | should work by the standard | should work by the standard | should work by the standard | - | It does not send live heart rate |
| Trackers for children | - | - | - | - | - | No open route known |
| Wear OS watch with heart-rate broadcast | should work by the standard | should work by the standard | - | should work by the standard | should work by the standard | Live heart rate is started on the watch |
| Wear OS watch without broadcast | - | should work by the standard | - | should work by the standard | should work by the standard | |
| Samsung Galaxy Watch with Wear OS | - | should work by the standard | - | should work by the standard | should work by the standard | All-day values come through the maker's app |
| Other Wear OS 3 watches | - | should work by the standard | - | should work by the standard | should work by the standard | |
| Apple Watch | - | - | should work by the standard | should work by the standard | tested with a simulator | You have to sign our watch app yourself |
| Garmin watches | should work by the standard | should work by the standard | should work by the standard | should work by the standard | - | Live only on models that can broadcast heart rate over Bluetooth |
| Polar watches | should work by the standard | should work by the standard | should work by the standard | should work by the standard | - | Live only on models with a heart-rate sensor mode |
| COROS watches | should work by the standard | should work by the standard | should work by the standard | should work by the standard | - | Live only when the model offers heart-rate broadcast |
| Suunto watches | - | should work by the standard | should work by the standard | should work by the standard | - | |
| Amazfit watches and bands | should work by the standard | should work by the standard | should work by the standard | should work by the standard | - | Live only when the model offers heart-rate sharing |
| Xiaomi and Redmi watches and bands | should work by the standard | should work by the standard | should work by the standard | should work by the standard | - | Live only when the model offers heart-rate broadcast |
| Huawei and Honor watches and bands | should work by the standard | - | should work by the standard | should work by the standard | - | Live only when the model offers heart-rate broadcast |
| Withings watches and sleep mats | - | should work by the standard | should work by the standard | should work by the standard | - | |
| WHOOP bands | should work by the standard | should work by the standard | should work by the standard | should work by the standard | - | Live only with heart-rate broadcast switched on |
| Oura and other rings | - | should work by the standard | should work by the standard | should work by the standard | - | |

What a maker's app passes on to Health Connect or Apple Health is decided by that app. It can be less than the app shows itself.

## Sensors for training

| Device family | Bluetooth | Health Connect | Apple Health | File | Watch app | Open service |
|---|---|---|---|---|---|---|
| Heart-rate chest straps and armbands | tested with a simulator | - | - | - | - | Heart Rate, 0x180D |
| Running speed and cadence sensors | tested with a simulator | - | - | - | - | Running Speed and Cadence, 0x1814 |
| Cycling speed and cadence sensors | tested with a simulator | - | - | - | - | Cycling Speed and Cadence, 0x1816 |
| Cycling power meters | tested with a simulator | - | - | - | - | Cycling Power, 0x1818 |
| Smart trainers | tested with a simulator | - | - | - | - | Fitness Machine, 0x1826 |
| Treadmills, rowers, bikes and cross trainers | tested with a simulator | - | - | should work by the standard | - | Fitness Machine, 0x1826 |
| Bike computers | - | - | - | should work by the standard | - | Activities as FIT, courses as FIT, TCX or GPX |
| Earphones with a heart-rate sensor | should work by the standard | - | should work by the standard | - | - | Heart Rate, 0x180D, if the model offers it |

Sensors that only use ANT+ do not work. Phones and computers rarely have the needed radio.

## Gym equipment by make

One make can have models with and without open Bluetooth. What counts is whether the machine offers one of the services
above. If it is not in the list of sensors in the app, it does not.

| Make | Bluetooth | File | Open service |
|---|---|---|---|
| Concept2 rowers, ski machines and bikes with a PM5 monitor | should work by the standard | should work by the standard | Fitness Machine; an older monitor needs new software from the maker first |
| Rowers with a water tank and a Bluetooth module, as from WaterRower | should work by the standard | - | Fitness Machine, by the module |
| Wahoo smart trainers | should work by the standard | - | Fitness Machine and Cycling Power |
| Garmin Tacx smart trainers | should work by the standard | - | Fitness Machine and Cycling Power on newer models |
| Elite, Saris, JetBlack and Zwift smart trainers | should work by the standard | - | Fitness Machine and Cycling Power on newer models |
| Indoor bikes of Schwinn and Bowflex with open Bluetooth | should work by the standard | - | Fitness Machine or Cycling Power, by model |
| Treadmills of Horizon and others with open Bluetooth | should work by the standard | - | Fitness Machine, by model |
| Technogym, Life Fitness, Matrix and Precor machines in gyms | should work by the standard | should work by the standard | Fitness Machine only on some models; often only the maker's own app |
| Keiser bikes | - | - | They send their values in a way of their own |
| Peloton and NordicTrack machines | - | should work by the standard | No open service known. A heart-rate sensor can be used at the same time |

Any treadmill can be used without a connection: the distance comes from your steps, and you can type in what the
machine shows.

## Health devices

| Device family | Bluetooth | Health Connect | Apple Health | File | Watch app | Open service |
|---|---|---|---|---|---|---|
| Weight scales | tested with a simulator | should work by the standard | should work by the standard | should work by the standard | - | Weight Scale, 0x181D |
| Body composition scales | tested with a simulator | should work by the standard | should work by the standard | should work by the standard | - | Body Composition, 0x181B |
| Scales that only talk to the maker's app | - | should work by the standard | should work by the standard | should work by the standard | - | No open service, values come through the maker's app |
| Blood-pressure cuffs | tested with a simulator | should work by the standard | should work by the standard | - | - | Blood Pressure, 0x1810 |
| Blood-glucose meters | tested with a simulator | should work by the standard | should work by the standard | - | - | Glucose, 0x1808 |
| Continuous glucose sensors | - | should work by the standard | should work by the standard | - | - | Values come through the maker's app |
| Pulse oximeters | tested with a simulator | should work by the standard | should work by the standard | - | - | Pulse Oximeter, 0x1822 |
| Thermometers | tested with a simulator | should work by the standard | should work by the standard | - | - | Health Thermometer, 0x1809 |

Many cheap scales, cuffs and oximeters use their own closed way of talking. They work only when their app writes to Health Connect or Apple Health.
The battery level is read from every sensor that has the Battery service, 0x180F.

## Phones and computers as sensors

| Source | State | Note |
|---|---|---|
| Position | tested with a simulator | |
| Step counter | tested with a simulator | |
| Barometer | should work by the standard | Many phones have none |
| Movement for the sleep estimate and the alarm in light sleep | should work by the standard | Labelled as an estimate |
| Movement for repeat counting | tested with a simulator | Labelled as an estimate |
| Camera for pulse and breathing rate | tested with a simulator | Labelled as an estimate. Made-up pictures of a finger and a chest were used, no real ones |
| Microphone for snoring and noise | should work by the standard | Off by default, sound is not stored |
| Light sensor for the bedroom | should work by the standard | Sees nothing when the phone lies face down |

## A wrist tracker, step by step

The app of the maker must stay installed. Only that app can set up the tracker, update it and fetch its data.
The Bluetooth link between a tracker and its app is mostly closed and encrypted, and Paceborne does not use it.

### Live heart rate

1. On the tracker start the heart-rate broadcast. It is often in the quick settings, which open with a swipe down from the clock, or in the controls during an exercise. Some trackers also accept a connection in the first minutes of an exercise.
2. In Paceborne open the sensor list and choose the tracker.
3. If the tracker asks whether to share, allow it and start.

Good to know:

- Many trackers connect to only one app or machine at a time.
- Sharing uses more battery.
- When the signal is lost the recording goes on without heart rate and Paceborne tries to connect again. The tracker may ask for the tap once more.

### All-day values

The app of the maker shares these with Health Connect when you allow it. Which of them come through is decided by that app; the table shows what is usual. In the app of the maker, look in the settings or the profile for Health Connect, connections or partner apps, allow all, and also allow the access in the background.

| Value | Through Health Connect | Note |
|---|---|---|
| Steps, distance | tested with the real device | |
| Speed, step cadence | should work by the standard | |
| Floors, height gained | should work by the standard | Not every tracker counts floors itself |
| Exercises with route | should work by the standard | The route needs its own permission, and only opens while Paceborne is on the screen |
| Total energy used | should work by the standard | |
| VO2 max | should work by the standard | |
| Heart rate, resting heart rate, heart-rate variability | should work by the standard | |
| Breathing rate | should work by the standard | |
| Skin and body temperature | should work by the standard | |
| Sleep and sleep stages | should work by the standard | |
| Weight, body fat, food, water, glucose, periods | should work by the standard | Only what was entered in or imported to that app |
| Blood oxygen | - | Usually not shared by the app. Shown as missing, or read over an online connection |
| Zone minutes | - | Usually not shared by the app. Paceborne works out its own intensity minutes from heart rate |
| Heart traces and rhythm notices | - | Usually not shared by the app |
| Stress values | - | Usually not shared by the app |
| Readings of skin sweat | - | They usually stay on the tracker |

New values can take a while: first the tracker has to sync with the app of the maker, then that app passes them on, often every 15 minutes. Open that app and let it sync to do it at once.

### Optional online connection

| Value | State | Note |
|---|---|---|
| Activities with route, sleep and its stages, steps, distance, floors, energy, heart rate, resting heart rate, heart-rate variability, blood oxygen, breathing rate, temperature, weight, body fat, glucose, water, VO2 max | tested with a simulator | Optional and off by default. Also works on computers |
| Zone minutes, heart traces, rhythm notices | - | Not read. Paceborne works out its own intensity minutes from heart rate |

Some makers let you read your own data from their servers with OAuth 2.0. You do not need this where the phone already shares the values. It helps on a computer, and for what the phone does not get, such as blood oxygen. Paceborne brings no address and no client with it: you make a client of your own, once.

1. Open the page for developers of the service and make a project there. Switch on its health API for the project.
2. Make a client. Take "Desktop app" if you are asked for the kind: then Paceborne hears by itself when you have signed in. With a client for a web server it works as well, with any page of yours or a well-known one as the page to go back to.
3. If the project is in test mode, add your own account to the test users.
4. Download the file of the client. It is a small JSON file.
5. In Paceborne, open Settings, "Your data", "An online connection". Enter the address of the health API and open the file.
6. Choose what may be read. Only the parts for reading are offered. The route of an activity needs the part about places.
7. Press "Open the page", sign in, and come back. If nothing happens, copy the address of the last page of the browser into the field.

The first time, everything from the days that you choose is fetched. After that, new values come in about once an hour while Paceborne is open, or when you press "Fetch now". A value that the phone shares too is counted once.

How long a sign-in lasts is decided by the service. With a client in test mode it is often one week, and the page then asks you to sign in again. Some services let you take the project out of test mode for your own use, and then it lasts for months. What is offered and what it costs is up to the service as well.

The key to your account is kept by the store for passwords of the system: on Android, on iPhone, on a Mac and on Windows always, on Linux where there is one. Without one it is in a file that only you can read. It is never part of a backup, and it does not go to your other devices. Paceborne asks only for reading, and sends nothing of yours to the service.
