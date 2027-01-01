# What leaves your device

Paceborne has no account, no telemetry, no ads and no server of its own. Everything you record stays in the folder of the app on your device.

These parts use the network. Each is off until you switch it on, except where the table says that you press a button each time.

| Part | Asks | Gets to know | How it starts |
|---|---|---|---|
| Maps and heights | the map source you choose, see [MAPS.md](MAPS.md) | which area you look at | a switch |
| Satellite map | tiles.maps.eox.at | which area you look at | you choose it on a map, with maps switched on |
| Weather of an activity | api.open-meteo.com and archive-api.open-meteo.com | the day, and the place of the start rounded to 0.1 degrees, about 10 km | a switch |
| Weather of the day | api.open-meteo.com | the place of your last outdoor activity rounded to 0.1 degrees, about 10 km, at most every three hours while you look at the coach | a switch |
| More voices for the story | github.com | which pack you load | a button |
| Ready routes, see [ROUTES.md](ROUTES.md) | github.com | that you open the list, and which route you load | you open the list, and a button for each route |
| Packaged food by bar code or name | world.openfoodfacts.org | the bar code or the words | a button |
| An assistant for the coach | the address you enter | your question and the values you allow | you connect it |
| Other assistants | nobody: a program on the same device asks the app, with a key | the kinds of values you tick; it may pass them on, as you set it up | a switch |
| An online connection to a tracker maker, see [DEVICES.md](DEVICES.md) | the address you enter, and the sign-in of that service | which days and kinds of values are asked for, and when | you connect it; then once an hour while the app is open |
| Friends, clubs and boards | the server you choose, see [SERVER.md](SERVER.md) | what you share, value by value | you sign in |

As with every website, each of them also sees your internet address and that the request comes from Paceborne.

Weather data comes from [Open-Meteo](https://open-meteo.com/) under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). It is the value of a weather model for the area and the hour or the day, not a measurement at your place.

On Android the app keeps the number that the step sensor of the phone shows, all day, once you have allowed "Physical activity". It stays on the phone like everything else, and "Count steps with this phone" on the page "Trackers and watches" switches it off.

The microphone listens only in a night that you begin with "Listen for snoring and noise" on. Each tenth of a second becomes a few numbers and the sound is gone at once: no sound is saved or sent.

Pictures from the camera stay in memory and are gone at once: the app keeps a few numbers of each for the length of a measurement, and no picture is saved or sent.

Records of a clinic are read from Health Connect only when you press "From Health Connect" on the page "From a clinic", with a permission of their own for each kind. You see them before anything is kept.

Other apps on the phone get data in two ways only: through Health Connect or Apple Health when you allow writing there, and when you send a file or a picture yourself. Notifications can be set to say nothing about your values. If you join several devices of your own, they exchange encrypted files in a folder or an account that you choose. Private places cut the ends off a route before it is shared.

The web page with your data is a file that you make and save yourself. It holds no notes, no diary, no cycle and no body temperature, and the ways and values only when you switch them on. It loads nothing and contains no scripts. If you put it on a server, everybody who can open it there can read it.
