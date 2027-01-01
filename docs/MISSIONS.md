# Write your own mission

A mission is a plain text file. You can write one in any editor, or in the app, and send it to a friend. No programming is needed.

## The shortest way to start

Copy the example, change the words, save it as `my-mission.mission` and open it in Paceborne. If something is wrong, the app tells you the line.

```mission
mission night-bread
title Night Bread
minutes 15
summary The kitchen is out of flour, and it is nearly morning.
want tins, rope

scene start
  sfx radio-on
  NUALA: Courier? Are you awake? There's no flour, and fourteen people think there's bread.
  NUALA: Merrick's farm has a sack. Off you go, gently now, the road's wet.
  sfx radio-off

scene 40%
  sfx radio-on
  IONA: That's the farm on your left. The sack is by the back door.
  give tins 2
  IONA: Speed up if you'd like the short way, over the field. Keep on as you are for the lane.
  choice field 20 "The field" "The lane"
  a
    IONA: The field. Brave. There's a tide asleep behind that hedge.
    sfx drift-near
    IONA: And now it's awake. Quicker than you were, please!
    chase hedge 45
    win
      IONA: Clear! Not a crumb lost.
      set bread-saved
    lose
      IONA: They've had the sack off you. Half a sack. We'll make rolls.
    end
  b
    IONA: The lane it is. Nothing here but puddles.
    set bread-saved
  end
  sfx radio-off

scene end
  sfx gate
  if bread-saved
    NUALA: A whole sack! There'll be a loaf with your name on it.
  else
    NUALA: Rolls, then. Small ones. Very small ones.
  end
```

## How it is built

**The top** says what the mission is.

| Line | Meaning |
|---|---|
| `mission night-bread` | A short name for the file. Small letters, digits and dashes. Always the first line. |
| `title Night Bread` | What people see. |
| `kind side` | `story`, `side`, `interval`, `race`, `beginner`, `radio`, `supply` or `home`. Without it: `story`. |
| `series salt-race` | The short series that the mission belongs to, see below. Leave it out for a mission of its own. |
| `season 1` and `number 3` | The place in a series. Leave them out for a single mission. |
| `minutes 15` | The planned length, 5 to 240. The runner can change it. |
| `needs other-mission` | Opens only when that mission has been finished. |
| `summary ...` | One or two sentences for the list. |
| `want tins, rope` | What is found more often on the way. |
| `fits evening, night` | For the radio: when it is best. `morning`, `afternoon`, `evening` or `night`. Without it: always. |
| `days 12-30 to 01-06` | For a special: the days of the year it is made for, the month first. On these days it stands at the top of the story page. It can be run on any other day too. |
| `drills chair-squat 6, march 20` | Exercises to do before setting off, each with how many times. The start page shows them with the moving figure. The names are those of the exercise library, such as `chair-squat`, `squat`, `calf-raise`, `march`, `high-knees` and `leg-swing`. |

**A supply run** (`kind supply`) has no length: it goes on until the runner stops. It begins with `scene start`. The scenes in the middle go round, one every four minutes, so each must make sense at any time and more than once. `scene end` is heard when the runner stops. Things are found twice as often as in other missions, and nobody chases anybody. Two are in `story/supply`.

**Scenes** come next. `scene start` is the first, `scene end` the last, and between them `scene 40%` begins when 40 % of the planned time or distance is done. They must be in order. Between scenes the runner hears their own music.

**In a scene** each line does one thing.

| Line | What happens |
|---|---|
| `IONA: Hello.` | Iona speaks. The name is written in capitals. |
| `IONA (whisper): Hello.` | The same, in a style. |
| `sfx bell` | A sound. |
| `music hope` | A short piece of music. |
| `pause 2` | Two seconds of silence. |
| `give rope 2` | The runner gets two ropes for the base. |
| `set bread-saved` | Leaves a mark that you can ask about later, in other missions too. |
| `codex drift` | Opens a page of the codex. |
| `effort hard 60` | Sixty seconds at an effort: `easy`, `steady` or `hard`. For interval missions. |
| `move chair-squat 40` | Forty seconds of an exercise, which the screen shows as a moving figure. For sessions at home. The names are those of the exercises in `crates/gym/src/moves`. |
| `# note` | A note to yourself. The app skips it. |

You can indent lines as you like. It only helps the eye.

## A session for at home

A mission can also be a strength session on the kitchen floor. Use `kind home`, one long `scene start` and a `scene end`, no chases, `move` for each exercise and `effort easy` for each rest:

```
NUALA: The logs are on the ground. Feet as wide as your shoulders. Sit back, as if there was a stool behind you, and stand up.
move squat 40
TAM: Next is the door. Hands on the wall.
effort easy 15
move wall-push-up 40
```

The clock goes on although nobody gets anywhere, and one scene follows the other at once. Distance, pace and finds play no part. During a rest the screen already shows the next exercise. For a movement that has no figure write `effort steady`.

Say each movement so that somebody can do it without a picture. Give an easier way with it. The second time round a few words are enough. Say once that a sharp pain means stop. Look at `story/side/side09.mission` for a whole one.

## Chases

```
chase hedge 45
win
  IONA: Clear!
lose
  IONA: They got the sack.
end
```

The number is the length in seconds, 20 to 240. From 45 to 90 works best. The app compares the runner with their own pace just before, so a chase is fair for a walker and for a fast runner. Whoever keeps the old pace is caught. Whoever goes a little quicker gets away. Say so before it starts: "quicker than you were" is enough. Never ask for a sprint.

Write both endings with the same care. Being caught should cost something and never end the mission. Somebody who has switched chases off hears the `win` part.

## Choices

```
choice field 20 "The field" "The lane"
a
  ...
b
  ...
end
```

The runner has 20 seconds (10 to 60 is allowed). Speeding up for a few seconds takes the first way. Keeping on takes the second. There are buttons too. Let somebody say this aloud, because the phone is in a pocket.

The app remembers a choice. After this one, `if field-a` or `if field-b` works, in this mission and in later ones. Give your choices names that nobody else will use.

## If

```
if bread-saved
  NUALA: A whole sack!
else
  NUALA: Rolls, then.
end
```

`else` can be left out. A mark that was never set counts as no.

Four marks are there by themselves, by the time at which the run began: `morning`, `afternoon`, `evening` and `night`.

## What you can use

**People**: everybody in [story/cast.md](../story/cast.md). Write the id in capitals, such as `PILLAI`.

**Styles**: `whisper`, `shout`, `radio`, `sad`, `warm`, `afraid`, `laughing`.

**Sounds**: `radio-on`, `radio-off`, `static`, `door`, `gate`, `footsteps`, `bell`, `foghorn`, `waves`, `gulls`, `wind`, `rain`, `thunder`, `engine`, `crash`, `flare`, `drift-far`, `drift-near`, `cheer`, `heartbeat`.

**Music**: `theme`, `calm`, `tension`, `chase`, `hope`, `loss`.

**Items**: `lamp-oil`, `rope`, `tins`, `bandage`, `copper`, `timber`, `seeds`, `tools`, `batteries`, `cloth`, `books`, `medicine`.

## Voices

The missions that come with the app have recorded voices. Your own mission is read by the voice of the phone. If you change a word in one of ours, that line is read by the phone too, until it has been recorded again.

## Advice from the lamp room

- Half an hour of running needs only five to seven minutes of talk: about 700 to 1,100 words in six to nine scenes.
- Somebody was deep in a song a second ago. Begin each scene with who is speaking and where the courier is.
- The courier never speaks. One click is yes, two are no.
- Do not say how far or how fast. One person walks your mission and another runs it, and both should believe you.
- Do not write anything that would make a person run across a road.
- Read it aloud. Then cut a third.

[story/world.md](../story/world.md) describes the coast, the rules of the Drift and what the characters want. It gives the whole story away.

## Puzzles and extras

[story/puzzles.md](../story/puzzles.md) holds the small puzzles of the codex and [story/extras.md](../story/extras.md) the notes from behind the story. Each begins with `## id: Title` and a line `needs` with the mission that opens it. A puzzle also has `answer`, with `|` between answers that are all right, `hint` and `found`. Nothing in the story may wait for a puzzle.

[story/walk.md](../story/walk.md) is the slow story. Its parts stand in order and open with the steps of the day.

## Short series

[story/series.md](../story/series.md) holds the short stories to run: a few missions that belong together and stand outside the big story. A series begins with `## id: Name`, a line `short` for the list and a text about it. Its missions carry the line `series id`, a `number` from 1 on, and `needs` with the one before. After it come the letters, one for each mission, each with a line `needs` and the mission that opens it.

A series can be set anywhere: on a ship between the stars, in the year 1752, in a valley with a dragon. Or it can train for something. What is found on the way still comes home to Harrow.

## Share it

Send the file as it is. It is only text, so it opens on every phone and computer, and anybody can read what is in it before they run it.

If you would like it to become part of Paceborne, put it in `story/side` and open a pull request. By doing that you share it under the Apache-2.0 licence. It must be your own work. The tests check that every mission can be read and that its people, sounds and items exist:

```
cargo test -p paceborne-story
```
