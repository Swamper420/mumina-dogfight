# Dogfight

![An F-15 banks over the island in a storm while lightning strikes behind the cliffs](docs/storm.webp)

Fighter jets over an island, the Torne Valley or Toholampi, for up to 16 players and bots. It is a game for the arcade of a [Mumina](https://github.com/Swamper420/mumina) server, so you keep talking to your friends while you shoot at them.

**[Download dogfight.mgame](https://github.com/Swamper420/mumina-dogfight/releases/latest/download/dogfight.mgame)** or [watch the trailer](https://swamper420.github.io/Mumina/#dogfight) first.

- Eight planes with guns, guided missiles and flares
- Teams or everybody alone, with bots that fill the empty seats
- Day, sunset, night, storm and winter, with clouds to hide in
- A camera that rides along with your missile
- The last kill of every round again, in slow motion
- Three maps, each with two team bases and a shared airfield for repairs
- Keyboard on the desktop, thumbs on the phone

| | |
|---|---|
| ![The same turn by day](docs/day.webp) | ![The same turn at sunset](docs/sunset.webp) |
| ![The same turn at night](docs/night.webp) | ![A fireball in slow motion under the words Final kill](docs/kill.webp) |

## Add it to a server

You need a Mumina server and apps of version 10.6 or newer. Players need a graphics card, and nobody has to install anything: the app gets the game from the server.

1. Download [dogfight.mgame](https://github.com/Swamper420/mumina-dogfight/releases/latest/download/dogfight.mgame).
2. In Mumina, open **Settings → Server → Arcade → Add or Update a Game** and pick the file. You have to be a SuperUser for that. On the server itself, `mumina-server arcade add dogfight.mgame` does the same.

The game shows up behind the Arcade button. To update it, add the newer file the same way.

**"Failed to make memory executable"?** The systemd service that came with Mumina 10.6.0 and older doesn't allow games yet. [Allow it once](https://github.com/Swamper420/mumina/blob/main/docs/DEPLOYMENT.md#4-running-with-systemd), then start the game again.

The game runs in a sandbox. It can't reach files, the network or the voice chat, neither on the server nor on a player's device.

## Choose a map

The first player picks **Battle → Map**. From Island, press **Tab** and then **Left** for Toholampi or **Right** for Ylitornio-Aavasaksa. On a phone, tap the arrows. Changing maps starts a fresh round for everyone and resets the round scores.

### Toholampi

![Flying along the Lestijoki towards the bridge and town centre](docs/toholampi.webp)

Follow the Lestijoki through the fields from Määttälä past Toholampi towards Laitala. Look for the church tower east of the river and the wind turbines on the skyline. The two teams have short landing strips in the northwest and southeast, with a shared runway west of town. All three are fictional.

The game uses a single water level, so the terrain follows the river's fall and some narrow bends are widened. The buildings, bridges and turbines are simplified scenery you can fly through.

### Ylitornio-Aavasaksa

![Looking north along the Torne past the border bridge, with Aavasaksa on the right](docs/aavasaksa.webp)

Follow the Torne north from Ylitornio. At the bridge, Övertorneå is on your left and Aavasaksa rises on your right. The landscape covers about 33 km on each side, including scenery beyond the usual 25 km battle area. The river is at zero on the altimeter. The two carriers on the river and the runway west of it are fictional. The buildings and bridge are simplified scenery.

### Winter

![Snow falling above the frozen Torne and the border bridge at Aavasaksa](docs/winter.webp)

The host can choose **Battle → Sky → Winter** on any map. From **Varied**, press **Left** once. Leave it on **Varied** to cycle through day, sunset, storm, night and winter. Snow falls below the clouds, the rivers freeze around the open water by the carriers, and the runways stay clear.

## How to play

![Behind an enemy at 11 g, with the lock on and the orange ring ahead of it](docs/fight.jpg)

It flies like the jets in Battlefield: the keys are the stick, and the plane stays the way it is when you let go. To turn, roll to the side and pull. Keep an enemy in front of you until the box says LOCK, then launch. For the gun, shoot at the orange ring, not at the plane. No mouse is needed, not even in the menu.

| | |
|---|---|
| Down, up | pull the nose up, push it down. The menu can swap them |
| Left, right, or A, D | roll |
| Q, E | nose left and right with the rudder, to aim the gun |
| W | gas |
| Shift | afterburner |
| S, Ctrl | airbrake, for tighter turns |
| Space | gun |
| Enter, F, R | missile |
| X, C, G | flares, against a missile behind you |
| V | cockpit |
| Z, B | hold to fly along with your [missile](docs/missile.webp) and see it hit |
| T | next target |
| Tab | scores |
| M | music |
| -, + | volume, also a slider in the menu |
| Esc | another plane, settings |

With "Flying: Easy" in the menu, left and right turn at the same height and the plane banks and levels out by itself.

On a phone the left thumb flies, and the right one has the buttons. CHASE at the top follows your missile.

- A missile loses you if you turn hard at the last moment, or use flares.
- Fly over your team's carrier or landing strip, or the shared airfield, for repairs and faster refills of missiles and flares.
- Hard turns cost speed. Diving brings it back.
- The first player chooses the map, teams or everybody alone, the number of planes, how good the bots are, the length of a round and the sky.
- Every round ends with its last kill in slow motion. Esc skips it.
- When you break the sound barrier, the number below the speed lights up and you hear a [double boom](docs/sonic-boom.ogg).
- Team bases shoot at enemy planes. That is only for show and never hurts anybody.
- The menu also has the quality of the graphics, turns the shaking of the camera down or off, and silences the voices.

## Build it

You need Rust and the target for the sandbox, plus Mumina's packing tool. Take the tool from the commit of Mumina that `Cargo.toml` names:

```sh
rustup target add wasm32-wasip1
cargo install --locked --git https://github.com/Swamper420/mumina --rev <commit> mumina-arcade-tool
./build.sh
```

`cargo test --workspace` runs the tests. Try the game without a server or a window:

```sh
mumina-arcade try dogfight.mgame --seconds 10 --do 0.5:Enter --picture out.png
```

With `./build.sh --features dogfight-client/demo`, F9 lets the plane fly by itself and F1 to F6 jump to nice places, and F7 and F8 set off an explosion and flares ahead. F10 is nearly as fast as sound, F11 is in the clouds, 1 to 4 change the sky, 5 shows the last kill again, 6 selects winter, and 0 hides the instruments.

## What is where

- `rules/`: planes, flight, missiles, maps and the messages. Both halves use it.
- `server/`: the half that runs on the server: bots, missiles, damage, rounds and scores. It checks what the players' apps tell it.
- `client/`: the half that runs in the players' apps. It draws straight on the graphics card with [wgpu](https://wgpu.rs); the shaders are in `client/src/gfx/wgsl/`.
- `tools/`: makes the island, its light and the clouds (`cargo run --release -p dogfight-tools`), and turned the models and fonts into files for the game. `surfaces.py` cuts out the rudders, flaps and ailerons that move.
- `assets/`: what `tools/` made, sounds and ground textures. See [CREDITS.md](CREDITS.md).

## Rebuild the real-world maps

The baked maps ship in `assets/`. A normal build and the game itself need no map downloads. To refresh either map, install NumPy and Pillow, run its command below from the repository root, then run `./build.sh`.

```sh
python3 -B tools/toholampi.py /tmp/toholampi
python3 -B tools/aavasaksa.py /tmp/valley
```

Both scripts use `tools/valley.py` and cache the source data in the directory you give them. Toholampi uses four GeoTIFFs and two Overpass responses. Ylitornio-Aavasaksa uses two GeoTIFFs and one response. Keep the cache to repeat a build. A fresh query can include newer OpenStreetMap edits.

For another map, start with `Map` and `Layout` in `rules/src/land.rs`. Add it to `Map::ALL`, set the width, bases, runway and spawn height, and supply 2048 × 2048 client and 512 × 512 server grids covering the same square. The host menu, messages, radar and repairs use that definition. Set up the cover, scenery and camera views in `client/src/gfx/assets.rs`, `client/src/scenery.rs` and `client/src/game.rs`. The island uses baked lighting and procedural forests. Both valleys use measured land cover, a river mask and shadows computed when the map or sky changes.

## Licence

The code is under MIT or Apache 2.0, whichever you prefer. Map data, models, sounds, textures and fonts come from others, see [CREDITS.md](CREDITS.md).
