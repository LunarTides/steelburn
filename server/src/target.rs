use std::sync::Mutex;

use crate::{
    Shared,
    card::{LuaCard, SharedCard},
    game::SharedGame,
    player::{LuaPlayer, SharedPlayer},
};
use mlua::prelude::*;
use serde::Serialize;
use ulid::Ulid;

#[derive(Debug, Clone)]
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

impl Target {
    /// Locks both players.
    pub fn from_string(string: &str, game: &SharedGame) -> Option<Self> {
        if let Ok(hash) = Ulid::from_string(string) {
            let game_lock = game.lock().unwrap();
            Some(game_lock.get_cards().get_with_hash(hash)?.clone().into())
        } else if string.starts_with("Player ") {
            let player_index = string.split("Player ").nth(1)?;

            let game_lock = game.lock().unwrap();
            if player_index == "1" {
                Some(game_lock.player1.clone().into())
            } else if player_index == "2" {
                Some(game_lock.player2.clone().into())
            } else {
                None
            }
        } else {
            None
        }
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

impl From<Target> for LuaTarget {
    fn from(value: Target) -> Self {
        Self {
            target: Shared::new(Mutex::new(value)),
        }
    }
}

#[derive(Default, PartialEq, Eq, Serialize, Clone, Debug)]
pub enum TargetType {
    #[default]
    None,
    All,
    Players,
    Minions,
    EnemyMinions,
    FriendlyMinions,
}

impl FromLua for TargetType {
    fn from_lua(value: LuaValue, _: &Lua) -> LuaResult<Self> {
        value.as_string().map_or_else(
            || Err(LuaError::runtime("The target type must be a string")),
            |value| match value.to_string_lossy().to_lowercase().as_str() {
                "none" => Ok(Self::None),
                "all" => Ok(Self::All),
                "players" => Ok(Self::Players),
                "minions" => Ok(Self::Minions),
                "enemy_minions" => Ok(Self::EnemyMinions),
                "friendly_minions" => Ok(Self::FriendlyMinions),
                val => Err(LuaError::runtime(format!("No such target type '{val}'"))),
            },
        )
    }
}

impl IntoLua for TargetType {
    fn into_lua(self, lua: &Lua) -> LuaResult<LuaValue> {
        match self {
            Self::None => Ok(lua.to_value("none")?),
            Self::All => Ok(lua.to_value("all")?),
            Self::Players => Ok(lua.to_value("players")?),
            Self::Minions => Ok(lua.to_value("minions")?),
            Self::EnemyMinions => Ok(lua.to_value("enemy_minions")?),
            Self::FriendlyMinions => Ok(lua.to_value("friendly_minions")?),
        }
    }
}
