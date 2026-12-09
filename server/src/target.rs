use std::sync::Mutex;

use crate::{
    Shared,
    card::{LuaCard, SharedCard},
    player::{LuaPlayer, SharedPlayer},
};
use mlua::prelude::*;

pub enum Target {
    Card(SharedCard),
    Player(SharedPlayer),
}

impl From<SharedCard> for Target {
    fn from(value: SharedCard) -> Self {
        Self::Card(value)
    }
}

impl From<SharedPlayer> for Target {
    fn from(value: SharedPlayer) -> Self {
        Self::Player(value)
    }
}

impl From<Target> for Shared<Target> {
    fn from(value: Target) -> Self {
        Self::new(Mutex::new(value))
    }
}

impl PartialEq for Target {
    fn eq(&self, other: &Self) -> bool {
        let self_hash = match self {
            Self::Card(card) => card.lock().unwrap().hash.to_string(),
            Self::Player(player) => player.lock().unwrap().get_indexed_name(),
        };
        let other_hash = match other {
            Self::Card(card) => card.lock().unwrap().hash.to_string(),
            Self::Player(player) => player.lock().unwrap().get_indexed_name(),
        };

        self_hash == other_hash
    }
}

pub struct LuaTarget {
    pub target: Shared<Target>,
}

impl LuaUserData for LuaTarget {
    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        // TODO: Add some common methods between cards and players.
        methods.add_method("is_card", |_, this, ()| {
            Ok(matches!(*this.target.lock().unwrap(), Target::Card(_)))
        });
        methods.add_method("is_player", |_, this, ()| {
            Ok(matches!(*this.target.lock().unwrap(), Target::Player(_)))
        });
        methods.add_method("as_card", |lua, this, ()| {
            // Absolutely cursed
            Ok(match &*this.target.lock().unwrap() {
                Target::Card(card) => <SharedCard as Into<LuaCard>>::into(card.clone())
                    .into_lua(lua)
                    .unwrap(),
                _ => LuaNil,
            })
        });
        methods.add_method("as_player", |lua, this, ()| {
            Ok(match &*this.target.lock().unwrap() {
                Target::Player(player) => <SharedPlayer as Into<LuaPlayer>>::into(player.clone())
                    .into_lua(lua)
                    .unwrap(),
                _ => LuaNil,
            })
        });
        methods.add_method("closest_player", |_, this, ()| {
            Ok(match &*this.target.lock().unwrap() {
                Target::Player(player) => <SharedPlayer as Into<LuaPlayer>>::into(player.clone()),
                Target::Card(card) => <SharedPlayer as Into<LuaPlayer>>::into(
                    card.lock().unwrap().owner.clone().unwrap(),
                ),
            })
        });
    }
}

impl From<Shared<Target>> for LuaTarget {
    fn from(value: Shared<Target>) -> Self {
        Self { target: value }
    }
}
