# Credits

The code, island, twelve Blender airframes, carrier and scenery meshes were made for this game. The following credits cover external assets, data and earlier models.

## Earlier aircraft and carrier models (CC0, OpenGameArt)

- The first eight planes: ["Fighter jets"](https://opengameart.org/content/fighter-jets-0) and ["Adversary aircraft"](https://opengameart.org/content/adversary-aircraft) by captainahab62
- Carrier: "Early French aircraft carrier Bearn" by captainahab62

## Miku mode (CC BY 4.0, Sketchfab)

- ["Miku PDE (With Bones)"](https://sketchfab.com/3d-models/miku-pde-with-bones-3c61af36882346c68a495e4b514f659b) by [zHairezt](https://sketchfab.com/zHairezt), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Converted for this game, with lighter meshes, smaller pictures, and the arms lowered for missiles.
- Hatsune Miku is a character of Crypton Future Media, INC., [piapro.net](https://piapro.net). This game is not affiliated with or endorsed by them.

## Sounds and music (CC0, OpenGameArt)

- "Missile sound" by mikeask
- "Underwater or space engine rumble" by gmason
- "Chunky Explosion" by joth
- ["Explosions"](https://opengameart.org/content/explosions-4) by ezduzziteh
- "Wind whoosh loop" by sketchman3
- Music: "Gravity Turn" by vitalezzz

The game synthesizes the sonic boom, gun, warnings, clicks and cockpit sounds. The [Mach 1 preview](docs/sonic-boom.ogg) mixes the boom with the engine and wind.

## Voices

Made with the speech synthesis [Piper](https://github.com/OHF-Voice/piper1-gpl). Nobody's voice was recorded for this game. The voices learned from recordings in the public domain:

- The plane: `en_US-ljspeech-high`, from the [LJ Speech](https://keithito.com/LJ-Speech-Dataset/) dataset
- The radio: `en_US-john-medium`, from recordings for LibriVox, prepared by Bryce Beattie

## Ground (CC0, [Poly Haven](https://polyhaven.com))

`aerial_beach_01`, `rocky_terrain_02`, `aerial_grass_rock`, `marble_cliff_03`, `snow_02`

## Fonts (SIL Open Font License 1.1)

- Rajdhani by the Indian Type Foundry, [licence](licences/Rajdhani-OFL.txt)
- B612 Mono by the B612 Project Authors, [licence](licences/B612-OFL.txt)

## Ylitornio-Aavasaksa and Toholampi

- Elevation is [Copernicus DEM GLO-30](https://dataspace.copernicus.eu/explore-data/data-collections/copernicus-contributing-missions/collections-description/COP-DEM), tiles N66 E023, N63 E023 and N63 E024. The terrain is resampled, shifted to the river level and graded for the runways. Produced using Copernicus WorldDEM-30 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved.
- Summer ground colours use [Copernicus Sentinel-2](https://dataspace.copernicus.eu/data-collections/copernicus-sentinel-missions/sentinel-2) imagery. Contains modified Copernicus Sentinel data (2021). Level-2A scenes [34VFR on 29 June](https://earth-search.aws.element84.com/v1/collections/sentinel-2-l2a/items/S2A_34VFR_20210629_1_L2A) and [34WFU on 2 July](https://earth-search.aws.element84.com/v1/collections/sentinel-2-l2a/items/S2A_34WFU_20210702_4_L2A) via Element 84 Earth Search. [The offline builder](tools/satellite.py) crops, reprojects and colour-corrects the visible bands.
- Forests, fields and water are adapted from Zanaga et al., [ESA WorldCover 10 m 2021 v200](https://doi.org/10.5281/zenodo.7254221), tiles N66E021, N63E021 and N63E024, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). © ESA WorldCover project 2021 / Contains modified Copernicus Sentinel data (2021) processed by ESA WorldCover consortium.
- Roads, rail, bridges, building footprints, field boundaries, turbine sites and the course of the Lestijoki are based on © [OpenStreetMap contributors](https://www.openstreetmap.org/copyright), via Overpass, 31 December 2026 and 1 January 2027. The derived OpenStreetMap data in [assets/aavasaksa](assets/aavasaksa) and [assets/toholampi](assets/toholampi) are available under the [Open Database License 1.0](https://opendatacommons.org/licenses/odbl/1-0/). The queries and conversions are in [tools/aavasaksa.py](tools/aavasaksa.py), [tools/toholampi.py](tools/toholampi.py), [tools/valley.py](tools/valley.py) and [tools/streets.py](tools/streets.py). Roads and tracks use separate surface types. Building shapes and heights are approximations. The airport detour, drives, gardens and tractor tracks are illustrative. Some narrow river sections are widened.
