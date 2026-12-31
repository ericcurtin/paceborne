# Maps

This page says where the maps in Paceborne come from, what the providers allow, what they get to know, and how to use your own tiles.

The map is drawn on the device from open data.
No account and no key is needed, and Paceborne has no server of its own in between.
**Maps from the network are off until you switch them on.**
Until then nothing is asked for, and the app shows what is already saved on the device.

## What is sent

A map is made of square tiles.
To show an area, the app asks the provider for the tiles of that area.
The provider therefore sees:

- your internet address, as with every website
- the addresses of the tiles, and **they reveal which area you look at**
- that the request comes from Paceborne: `Paceborne/VERSION (+https://github.com/ericcurtin/paceborne)`

Nothing else is sent: no position, no route, no activity, no name and no number for the device.
Still, somebody who looks at the map around their home every day shows the provider roughly where they live.
Three things help:

- Save the areas you use once. After that they come from the device.
- Use a map file of your own, see below. Then nothing is sent at all.
- Leave maps switched off. Recording, distance and pace work without them.

Routes are planned on the device. The roads and paths come from the same tiles, so planning a route asks for the tiles around it and tells nobody where you want to go.
The named trails near a place come from these tiles as well. Looking them up asks for the tiles up to 10 km around it, and names no trail.

## Sources

### Maps

| Source | Data | Save areas | Terms |
|---|---|---|---|
| OpenFreeMap (default) | OpenStreetMap in the OpenMapTiles layout | yes, within the limits below | https://openfreemap.org/tos/ |
| VersaTiles | OpenStreetMap in the Shortbread layout | no, large areas may not be fetched in advance | https://versatiles.org/terms/ |
| OpenStreetMap | the same layout, updated within minutes | no, fetching in advance is forbidden | https://operations.osmfoundation.org/policies/vector/ |
| Your own address or file | OpenMapTiles, Shortbread or Protomaps layout | from an address, yes | yours |

### Heights

Heights are used for the shading of hills, contour lines, climbs and the time that a route takes.

| Source | Data | Save areas | Terms |
|---|---|---|---|
| Terrain Tiles (default) | many open height models, about 10 to 30 m fine | yes | https://registry.opendata.aws/terrain-tiles/ |
| Mapterhorn | newer models, finer in many countries | no, its terms do not mention it | https://mapterhorn.com/data-access/ |

Heights can be switched off on their own.

### Pictures from space

These are asked for only while you have the satellite map open.

| Source | Data | Save areas | Terms |
|---|---|---|---|
| EOxCloudless 2017 | Sentinel-2, the whole world without clouds, 10 m for each point | no, its terms do not mention it | https://creativecommons.org/licenses/by/4.0/ |

The map can be made larger than the pictures are fine: from zoom 14 on they are only enlarged, and a path in a wood is not to be seen in them. The ways from the map lie over them for that reason.
The later years of the same pictures are not free for all uses, so they are not used.

Heights from a map are an estimate. A bridge gets the height of the valley below it, and narrow ridges are cut off. A climb of less than 2 m is not counted.

### Credits

The credits of the chosen sources are always shown on the map, because the licences ask for it:

- OpenFreeMap: "OpenFreeMap © OpenMapTiles Data from OpenStreetMap"
- VersaTiles: "© OpenStreetMap contributors, VersaTiles"
- OpenStreetMap: "© OpenStreetMap contributors"
- Terrain Tiles: the long list of its [sources](https://github.com/tilezen/joerd/blob/master/docs/attribution.md)
- Mapterhorn: "© Mapterhorn"
- Satellite: "[EOxCloudless](https://cloudless.eox.at) by EOX IT Services GmbH (Contains modified Copernicus Sentinel data 2017)"

OpenStreetMap data is available under the Open Database License. See https://www.openstreetmap.org/copyright.
Pictures of the map that you share need the credit as well.

## How the app treats the providers

These services are run by volunteers or paid for by donors, so the app takes little:

- at most 4 requests at the same time to one provider
- a tile is kept as long as the provider says, and longer when it has not changed
- after an error the app waits, and longer each time
- tiles that have left the screen are not asked for any more
- areas are only saved when you ask for it, and never in the background

OpenFreeMap allows 3000 tiles and 50 MB for each download. A larger area therefore takes several downloads, and you start each of them. The app says beforehand how many.

## Without a network

Everything works from what is on the device: the map, routes, turn cues, climbs and flights.
Where a tile is missing, the map shows what it knows from farther out, and says what is missing.

There are two kinds of saved tiles:

- **Saved areas and routes** stay until you delete them. A saved route also keeps a strip on both sides of it.
- **Tiles you have looked at** stay until the limit is reached, 200 MB at first. Then the ones you have not used for the longest time make room.

Deleting a saved area does not delete tiles that another saved area needs.

## Kinds of map

The button with the layers on every map changes what it shows.

| Kind | Shows |
|---|---|
| Street | streets, paths and hills in quiet colours |
| Outdoor | the same with lines of equal height |
| Satellite | pictures from space with the streets, paths and names over them. Small pictures in lists show the street map |
| Winter | pale ground, as under snow, so that a line on it is easy to see |
| Steepness | how steep the ground is, in steps |
| Sun side | which way the slopes face |

Steepness and sun side are worked out on the device from the height tiles. These are too coarse for short steep places.
They are no avalanche forecast. Read the bulletin of the region before you go.

"Hills in 3D" under the same button shows the part of the map that is open from the side, to turn, tilt and come closer.
It is drawn on the device from the same tiles. Heights are drawn 1.6 times as tall, so that hills are easier to see.

## Trails near you

"Trails near you" on the page of the routes lists the marked trails around a place: walking and cycling routes with a name, from local to international ones.
Each has a page with its way on the map, and a piece of it can be kept as a route.
The names come from the vector tiles, so this works with every source that has them. OpenFreeMap has them from zoom 12.
Only trails that OpenStreetMap has with a name are found, and only the part of a long trail that is near is shown.

## Your own tiles

Choose a file on the device:

- `.pmtiles` (version 3) or `.mbtiles`
- vector tiles in the OpenMapTiles, Shortbread or Protomaps layout. The app finds out which one it is.
- up to zoom 14 for all paths. With a lower zoom, small paths are missing.

Protomaps offers a tool that cuts an area out of its daily world file:

```
pmtiles extract https://build.protomaps.com/YYYYMMDD.pmtiles city.pmtiles --bbox=WEST,SOUTH,EAST,NORTH
```

Or enter the address of a tile server:

- with places for the numbers, such as `https://tiles.example.org/{z}/{x}/{y}.pbf`
- or the address of a TileJSON description

If you enter the address of a provider from the tables above, its limits still apply.

## What the map cannot do

- It shows what volunteers have mapped. A path may be missing, closed or private. Signs on the ground are right, and the map is not.
- The tiles do not contain everything that OpenStreetMap knows. Turn restrictions, traffic lights and lit ways are missing, so routes do not know about them.
- One-way streets and access rules are used where the tiles have them.
- Popular ways are only known from your own activities. There is no data from other people.
