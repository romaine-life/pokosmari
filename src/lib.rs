//! pokosmari serves https://pokosmari.romaine.life: a monster-catching RPG that runs in the
//! browser. The server hands out the game's files and logs the errors the game reports; the
//! game itself, and its saves, live in the browser. Its creatures come from
//! pokemon-generator ([`species`]).

pub mod selftest;
pub mod server;
pub mod species;
pub mod web;
