# Ready routes

"Ready routes" on the page of the routes shows a list of routes that can be loaded and followed.
The list and the routes are not part of the app. They are files on the release [routes](https://github.com/ericcurtin/paceborne/releases/tag/routes) of this repository, so a route can be added without a new version of the app.
The app asks for the list when somebody opens it, and for a route when somebody presses "Get".

## Before you add one

**A route can show where somebody lives.** People start and end at their own door, and everybody can load what is on the release.
Look at the first and the last point, and at places where the line stops or turns round.
Cut off those parts first, or take a start in a public place, such as a park or a station. Ask the person who recorded it.
Times, heart rates and names in the file are public as well: take them out.
What was loaded once cannot be called back.

## Add a route

You need write access to the releases, and the [GitHub command line](https://cli.github.com/).

1. Name the GPX file with small letters, digits and hyphens, such as `park-loop-5km.gpx`. This name is how the app knows that a route is already there, so keep it when you correct the file.
2. Bring the file into the app and read its length and climb there.
3. Get its size in bytes and its sum:

   ```
   wc -c park-loop-5km.gpx
   sha256sum park-loop-5km.gpx
   ```

4. Get the list, and add an entry for the route:

   ```
   gh release download routes -p routes.toml -R ericcurtin/paceborne
   ```

   ```toml
   [[route]]
   name = "Park loop"
   file = "park-loop-5km.gpx"
   area = "Town, Country"
   km = 5.0
   climb = 40
   size = 12345
   sha256 = "the sum, 64 characters"
   ```

   `climb` is in metres. All entries need all seven values.

5. Upload the route first and the list after it:

   ```
   gh release upload routes park-loop-5km.gpx -R ericcurtin/paceborne
   gh release upload routes routes.toml --clobber -R ericcurtin/paceborne
   ```

6. Check that every file on the list is there and right:

   ```
   cargo test -p paceborne-app --lib -- --ignored the_list_of_the
   ```

To take a route away, remove its entry, upload the list again, and delete the file with `gh release delete-asset routes park-loop-5km.gpx -R ericcurtin/paceborne`.
People who have loaded it keep it.
