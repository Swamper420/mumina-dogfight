//! The half of Dogfight that runs in the players' apps.

mod battlefield;
mod birds;
mod camera;
mod controls;
mod desk;
mod dress;
mod effects;
mod game;
mod gfx;
mod hud;
mod launches;
mod menu;
mod news;
mod prefs;
mod replay;
mod report;
mod ride;
mod scenery;
mod shake;
mod sound;
mod surfaces;
mod sync;
mod weather;

mumina_arcade_sdk::client_game!(game::Game);
