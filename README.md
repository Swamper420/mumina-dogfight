# Dogfight

![An F-16C banks over the Torne Valley in a storm](docs/storm.webp)

Fighter jets over an island, the Torne Valley or Toholampi, for up to 16 players and bots. It is a game for the arcade of a [Mumina](https://github.com/Swamper420/mumina) server, so you keep talking to your friends while you shoot at them.

**[Download dogfight.mgame](https://github.com/Swamper420/mumina-dogfight/releases/latest/download/dogfight.mgame)** or [watch the trailer](https://swamper420.github.io/Mumina/#dogfight) first.

- Twelve planes with guns, guided missiles and flares, including the F-16C Viper, F-35A Lightning II, JAS 39 Gripen, F-22 Raptor, MiG-31 Foxhound, Su-35S and Su-57, each in 1:1 real-world PBR operator camouflage with national insignia
- Rewritten damage-reactive flight physics: lost wingtips, fins, stabilizers, engine hits and hydraulic damage physically alter lift, roll trim, yaw stability, thrust and response; hold airbrake + pull for High-G / G-limiter override (11–12+ G) with G-LOC blackout, redout and over-G airframe stress
- Dynamic structural breakdown and battlefield destruction: struck aircraft shear off wingtips, fins and stabilizers in flight and shatter into real 3D airframe sections; explosions carve live blast craters into the terrain, leave deferred scorch decals, and break apart towns, hangars, wind turbines, parked jets and the Strike radar site
- Real fuel management and aerial refueling: full afterburner burns through a tank in three minutes — form up behind the orbiting **TEXACO 1** and **SHELL 2** KC-46 tankers to refuel from the flying boom, or pass over your base
- Live render-to-texture warp portals (`1`) and Miku grape cluster carpet bombs (`2`)
- Toholampi and Ylitornio-Aavasaksa with satellite-coloured farmland and boreal forests, mapped roads, bridges, moving traffic, 3D close-up grass, rivers and detailed Finnish timber villages
- Teams, everyone for themselves, or Strike with two flanking SAM batteries shielding an airfield command radar
- Independent time of day, calendar date (summer, Finnish *Ruska* autumn and snow-covered winter below 0 °C), temperature, humidity and weather (`Clear`, `Mist`, `Storm` or `Varied`)
- Fog that gathers in the valleys and swirls behind low planes, vapour that bursts over the wings in hard turns, and omnidirectional dynamic shadows from explosions, missiles and flares
- A camera that rides along with your missile
- Pilots under the glass, numbers on the fins and forests that throw real shadows
- Slow-motion final kills in timed battles
- Three maps, each with two team bases and a shared airfield for repairs and refueling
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

The game uses a single water level, so the terrain follows the river's fall and some narrow bends are widened. Bridge decks follow the grade between banks. Buildings and turbines can take damage, but flying into them does not cause a terrain collision.

### Ylitornio-Aavasaksa

![Looking north along the Torne past the border bridge, with Aavasaksa on the right](docs/aavasaksa.webp)

Follow the Torne north from Ylitornio. At the bridge, Övertorneå is on your left and Aavasaksa rises on your right. The landscape covers about 33 km on each side, including scenery beyond the usual 25 km battle area. The river is at zero on the altimeter. The two carriers on the river and the runway west of it are fictional. The border bridge uses a continuous series of decks and piers. The gravel road near the fictional runway takes a detour around its southern end.

### Seasons, time and weather

![Snow falling above the frozen Torne and the border bridge at Aavasaksa](docs/winter.webp)

Under **Battle**, the host can set **Time**, **Date**, **Temp**, **Humidity** and **Weather** (`Varied`, `Clear`, `Mist`, `Storm`) independently on any map. Leave **Time**, **Date** and **Weather** on **Varied** (and **Temp** / **Humidity** on **Auto**) to cycle across times of day, seasons and weather between rounds.

Setting **Temp** to `0 °C` or below (or choosing a winter **Date** with **Temp** on **Auto**) brings winter: snow falls below the clouds, rivers freeze around the open water by the carriers, and the runways stay clear. Above-freezing dates in September and October shift the forests and ground into Finnish *Ruska* autumn colours.

### Mist

![Aavasaksa standing out of the fog that fills the Torne valley](docs/mist.webp)

**Battle → Weather → Mist** fills the valleys with thick fog, leaving only the fells and the tops of the trees sticking out. Fly low and you cut a path through it that slowly closes behind you. Explosions blow holes into it. Higher **Humidity** increases condensation vapour, mist density and cloud cover.

## How to play

![Chasing an enemy over Toholampi at Mach 1.22 with missile lock](docs/fight.jpg)

Roll to the side and pull to turn. A bank tilts the lift sideways, so pull enough to hold your height. Roll back to level when you want to fly straight. Keep an enemy in front of you until the box says LOCK, then launch. For the gun, shoot at the orange ring, not at the plane. No mouse is needed, not even in the menu.

| | |
|---|---|
| Down, up | pull the nose up, push it down. The menu can swap them |
| Left, right, or A, D | roll |
| Q, E | nose left and right with the rudder, to aim the gun |
| W | gas |
| Shift | afterburner |
| J | start the aircraft’s maneuver, press again to cancel |
| S, Ctrl | airbrake; hold with pitch pull for High-G / G-limiter override |
| Space | gun |
| Enter, F, R | missile |
| X, C, G | flares, against a missile behind you |
| 1 | warp portal: 1st press shoots a ground portal, 2nd press warps out of it and leaves a live air portal behind (once per round) |
| 2 | Miku grape bomb: drops a giant Miku canister that splits midair into 10 bomblets (10 s cooldown) |
| V | cockpit |
| Z, B | hold to fly along with your [missile](docs/missile.webp) and see it hit |
| T | next target |
| Tab | scores |
| M | music |
| -, + | volume, also a slider in the menu |
| Esc | another plane, settings |

On a phone, move your left thumb sideways to roll and pull down to raise the nose. **Stick up** in the menu reverses the pitch direction. Lifting your thumb centres the stick and leaves you banked. Use your right thumb for the buttons. CHASE at the top follows your missile.

- The missiles you have left hang under your plane, and everybody can count them. The outer ones go first. Each is pushed off its rack and falls clear before its motor lights. Racks fill up again as you reload.
- A missile loses you if you turn hard at the last moment, or use flares.
- A plane that blows up leaves a cloud of scrap for a few seconds. Fly through it and it hurts, friend or foe. Turn away when you see **DEBRIS**. If the scrap finishes off an enemy, whoever shot down the first plane gets the kill.
- Fly over your team's carrier or landing strip, or the shared airfield, for repairs, refueling and faster refills of missiles and flares.
- A full tank holds three minutes of full afterburner (dry cruise burns much slower). Two KC-46 aerial refueling tankers (**TEXACO 1** at 2,200 m and **SHELL 2** at 2,600 m) orbit the battle area — fly behind a tanker's refueling boom to refill a full tank in six seconds.
- **CORNER** shows the speed in km/h for the fastest instantaneous level turn at your altitude. It lights up within 6% of that speed. **DEG/S** shows how fast your flight path is turning, including pulls and dives.
- The nose does not point exactly where you go. In a hard turn it leads, and the small circle with wings shows where the plane is really headed. **AOA** is the angle between the two, up and down. It lights up when the wings have nearly no more to give, and you feel them shake.
- Too slow, and the nose drops by itself until there is enough speed. Straight up you run out of it, slide back on your tail and fall around. Let go of the stick and wait.
- Above corner speed, ease off the throttle or use the airbrake. Below it, ease off the stick and accelerate. Holding a hard turn costs speed. Diving brings it back.
- The host chooses the map, mode, number of planes, bot skill, time, date, temperature, humidity and weather. Teams and Alone also have a round timer.
- Timed battles replay the last kill in slow motion. Esc skips it.
- Hard turns press water out of the air: first as two twisted vortices behind the wing tips, then as a cloud over the wings. It takes less in damp weather and near the clouds. High up, the engines leave contrails. All of it shows where a plane went.
- When you break the sound barrier, the number below the speed lights up and you hear a [double boom](docs/sonic-boom.ogg).
- Team bases shoot at enemy planes. That is only for show and never hurts anybody.
- **Graphics** goes from Low to Ultra. High adds softer light in corners and under wings, and rays of sun between the clouds. The game lowers it by itself when it runs slowly.
- The menu also has the quality of the graphics, turns the shaking of the camera down or off, and silences the voices.

## Strike

The host picks **Battle → Mode → Strike**. From the default settings press **Tab**, **Down**, **Right**, then **Enter** to ready up. On a phone, use the arrows and tap **Ready**. The first launch starts five seconds after both sides have pilots and at least one player is ready. Bots can fill empty seats.

- **First to three wins.** There is no round clock. Teams swap attack and defense every round. The HUD shows your role, surviving aircraft on each side, rounds won, the two flanking SAM batteries and the radar's four health segments.
- **Attack.** Follow the orange diamonds to the airfield site. Within 2.3 km, lock on and launch guided missiles (`Enter`, `F`, `R` or tap **Missile**). Destroy both flanking SAM batteries (two hits each) to drop the radar shield, then land four missile impacts on the Main Command Radar to destroy it. Terrain can block a shot.
- **Defend.** Intercept the attackers before the radar falls. Either team wins by eliminating the entire opposing wing. If both teams go down together, the defenders win if the radar survives.
- **One life per round.** Downed pilots spectate a surviving teammate and fly again at the next launch. Late arrivals can select **Join next round**. Esc returns to the hangar and gives up your current plane. Ready up again to rejoin.

The scoreboard appears for eight seconds between rounds and fourteen seconds after the match. The next match starts automatically if both sides are ready. Changing maps or modes starts a fresh match.

## Silly settings

The host finds these under **Battle** in the menu. They can change at any time without restarting the round, and none of them changes speed, damage or aim.

- **Miku mode.** Missiles become Mikus that hang under the wings and fly head first. Bullets are small ones, and each flare carries one down. Hold **Z** after a launch to ride along with her. Off by default.
- **Flares.** Disco or Classic colours. Disco is the default.
- **No HUD.** Nothing on the screen but the fight. Touch controls and the scoreboard still work.

Always there:

- The kill feed is not kind to anybody, and least of all to those who fly into the ground.
- The tower comments on how you fly. Turning off **Voices** silences it.
- Flocks of birds cross your path now and then and scatter. They never hurt your plane.
- After a match, a report lists everybody's kills, deaths, crashes, launches and top speed, with the insurance bill for the planes they lost.

## Aircraft maneuvers

Press **J** or tap the named button on the right. Check the strip above the flares for **READY**, an entry requirement or the remaining cooldown. Press again to cancel. A Cobra lowers the nose before returning control. You can still fire and use flares during a maneuver.

| Aircraft | Move | How to use it |
|---|---|---|
| Su-35S, Su-57 | Cobra | Fly level at least 250 m above the ground. Brake to about 550 km/h and press J. The nose pitches up to about 110° relative to the flight path while the plane continues forward and slows sharply. Watch the angle of attack (AOA) and accelerate after recovery. |
| F-22 Raptor | Power loop | Start level between 702 and 1152 km/h with 600 m of ground clearance, below 2600 m altitude and with at least 21 seconds of boost. The jet pulls through a vertical loop on afterburner. |
| Eurofighter, Rafale, F-16C, MiG-29, JAS 39 Gripen | Aileron roll | Roll through 360° at the aircraft’s available roll rate. Allow room to lose a little height. |
| F-14, F-35A, J-20, MiG-31 | Break | Bank hard and pull for a short turn. You take over still banked. |

For a roll or break, hold left or right when you press the button. With no input the jet follows your bank, defaulting to right when level. Both require 150 m of clearance. All moves require at least 1.5 times the current one-g stall speed. The Cobra’s upper limit is 648 km/h.

The [Sukhoi Cobra demonstration](https://saemobilus.sae.org/papers/analysis-su-27-flight-demonstration-1989-paris-airshow-901001) and [F-22 power loop](https://www.afimsc.af.mil/News/Art/igphoto/2002562441/) inspired the moves. The aircraft assignments, entry limits and cooldowns are game rules.

## Flight model

Players and bots use the same model. A plane has a nose and a direction of travel, and they are not the same. Lift comes from the angle of attack between them and grows until the wings stall, side force comes from sideslip, and thrust pushes along the nose. The stick talks to a flight computer, as in a modern jet: it asks for G at speed and for an angle of attack when slow, and the computer turns the nose to get it without exceeding the limits. Rolls go around the direction of travel. Rudders and tailplanes lose their grip as the air gets slow, but the F-22, Su-35S and Su-57 can still steer with their nozzles. The MiG-31 and F-14 rock from wing to wing near the stall. Drag increases with speed, with the square of lift at a given airspeed, and near the speed of sound. The Mach indicator, sonic boom and vapour cone use the local speed of sound.

The menu shows peak instantaneous performance at sea level. In a coordinated level turn at speed `v` and load `n`, the rate in radians per second is `g × sqrt(n² − 1) / v`. The wings need enough airspeed to generate that load, as described in the [FAA Airplane Flying Handbook](https://www.faa.gov/sites/faa.gov/files/regulations_policies/handbooks_manuals/aviation/airplane_handbook/11_afh_ch10.pdf). For example, the game’s Su-35S can briefly turn at 27°/s at 670 km/h. Drag slows it down during the turn.

Each plane represents a fixed combat weight. Public references include the [F-15](https://www.ang.af.mil/News/Commentaries/Article/863787/kingsley-airman-leverages-fabrication-background-to-keep-f-15s-airborne/), [Rafale](https://www.dassault-aviation.com/en/defense/rafale/specifications-and-performance-data/) and [Su-35](https://uacrussia.ru/en/aircraft/lineup/military/Su-35/) load limits and [MiG-31 low-altitude speed](https://www.aeroflight.co.uk/aircraft/types/type-details/mikoyan-gurevitch-mig-31-foxhound). Stall speeds, roll rates, thrust, drag and other airframe parameters include gameplay estimates. The Cobra commands a timed pitch angle; lift, drag and the loss of speed follow from it. The model omits spins, changes of weight, wind and the effect of a sideslip on roll. `cargo test -p dogfight-rules planes_in_numbers -- --ignored --nocapture` prints how each plane turns and accelerates.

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

With `./build.sh --features dogfight-client/demo`, F9 lets the plane fly by itself and F1 to F6 jump to nice places, and F7 and F8 set off an explosion and flares ahead. F10 is nearly as fast as sound, F11 is in the clouds, 1 to 4 change the sky, 5 shows the last kill again, 6 selects winter, F12 selects mist, 7 goes down to the treetops, 8 changes the map, 9 shows a parachute and the dust of a low pass, and 0 hides the instruments.

## What is where

- `rules/`: planes, flight, missiles, maps and the messages. Both halves use it.
- `server/`: the half that runs on the server: bots, missiles, damage, rounds and scores. It checks what the players' apps tell it.
- `client/`: the half that runs in the players' apps. It draws straight on the graphics card with [wgpu](https://wgpu.rs); the shaders are in `client/src/gfx/wgsl/`.
- `tools/`: makes the island, its light and the clouds (`cargo run --release -p dogfight-tools`), and packs the models and fonts for the game. Run `python3 -B tools/streets.py` after rebuilding the island terrain to update its towns and roads.
- `assets/`: what `tools/` made, sounds and ground textures. See [CREDITS.md](CREDITS.md).

## Edit and rebuild the models

[Open the individual Blender scenes](blender/) to inspect the geometry, hinges and bevels. The scenes use preview materials and typical dimensions in metres. In the game the renderer paints the surfaces and fits each building to its plot.

![The twelve aircraft meshes seen from behind](docs/aircraft.webp)

The Python builders are the source for both the scenes and the game meshes. Manual changes to a saved scene stay in that file. To change the game, edit its builder and run the matching command from the project root. These examples rebuild just the F-14 or the dormer house with Blender 5.3. Omit the names at the end to rebuild an entire set.

```sh
blender -b --factory-startup --python-exit-code 1 -P tools/blender_jets.py -- assets/models.bin assets/models.bin f14
blender -b --factory-startup --python-exit-code 1 -P tools/blender_scenery.py -- assets/models.bin assets/scenery.bin dormer
blender -b --factory-startup --python-exit-code 1 -P tools/blender_air_tanker.py -- blender/air_tanker.blend assets/air_tanker.bin
blender -b --factory-startup --python-exit-code 1 -P tools/blender_files.py -- target/blender f14 dormer
./build.sh
```

The fourth command writes fresh editable scenes to `target/blender`, leaving the copies in `blender/` alone. Use any filename from `blender/` without the extension. The jet builder handles the twelve aircraft, the scenery builder handles the carrier and all other props, and `tools/blender_air_tanker.py` builds the KC-46 aerial refueling tanker. The builders preserve unselected records in the existing game files.

On the two valley maps, [close scenery](client/src/gfx/assets/close.rs) adds window frames, sills, gutters and porch details to the packed meshes at startup. If you move a wall or change the slope of a roof in Blender, adjust the matching coordinates there too. Nearby street trees and [forest branches](client/src/gfx/wgsl/trees.wgsl) share [procedural foliage textures](client/src/gfx/foliage.rs). The four channels hold spruce, pine, birch and leafless winter twigs.

## How towns and roads are placed

![Island streets, the Torne bridge and the town of Toholampi seen at low altitude](docs/scenery.webp)

On the Finnish maps, `tools/streets.py` places every mapped building, including sheds. Simple ones become an oriented rectangle, and complex outlines and courtyards are split into wings. Where a building would touch a widened road or river, it is moved or trimmed slightly. Only buildings under the fictional airfields are left out. It uses tags, floor counts and footprint proportions to choose a model, with estimates where data is missing. Where possible, each entrance faces the closest street. The island uses six sites chosen for gentle terrain and a road planner that penalizes steep slopes and turns.

The placement pass rejects lots on steep ground, in water, on airfields and over neighboring lots or roads. It adds drives, yards, trees and hedges using the same spatial index. The terrain shader draws road and rail segments in metres using a lookup table of 64 m tiles. The client fits bridge approaches to the playable shoreline, which can differ from the mapped one. These are visual approximations of the locations.

## Rebuild Miku

Download the GLB named in [CREDITS.md](CREDITS.md), install NumPy and Pillow, and run `python3 -B tools/miku.py miku_pde_with_bones.glb assets/miku`. This writes the full mesh for missiles, lighter ones for the distance and for bullets and flares, and the four pictures.

## Rebuild the real-world maps

The baked maps ship in `assets/`. A normal build and the game itself need no map downloads. To refresh either map, install NumPy and Pillow, run its command below from the repository root, then run `./build.sh`.

```sh
python3 -B tools/toholampi.py /tmp/toholampi
python3 -B tools/aavasaksa.py /tmp/valley
```

Both scripts use `tools/valley.py` and `tools/streets.py` and cache the source data in the directory you give them. Toholampi uses four GeoTIFFs and two Overpass responses. Ylitornio-Aavasaksa uses two GeoTIFFs and one response. Keep the cache to repeat a build. A fresh query can include newer OpenStreetMap edits.

The two `summer.jpg` files supply the large-scale ground colours. To regenerate both, install Rasterio alongside NumPy and Pillow and run `python3 -B tools/satellite.py /tmp/dogfight-satellite` before building. It caches the red, green and blue bands from two summer 2021 Sentinel-2 scenes and aligns them with the 16 m terrain grid. The renderer adds small-scale ground texture, tree crowns and roads, shifts the foliage in autumn and covers the terrain with snow in winter.

For another map, start with `Map` and `Layout` in `rules/src/land.rs`. Add it to `Map::ALL`, set the width, bases, runway and spawn height, and supply 2048 × 2048 client and 512 × 512 server grids covering the same square. The host menu, messages, radar and repairs use that definition. Set up the cover, scenery and camera views in `client/src/gfx/assets.rs`, `client/src/scenery.rs` and `client/src/game.rs`. The island uses baked lighting and procedural forests. Both valleys use measured land cover, a river mask and shadows computed when the map or sky changes.

## Licence

The code is under MIT or Apache 2.0, whichever you prefer. Map data, models, sounds, textures and fonts come from others, see [CREDITS.md](CREDITS.md).
