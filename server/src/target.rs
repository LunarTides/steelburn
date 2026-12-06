use std::sync::Mutex;

use crate::{
    Shared,
    card::SharedCard,
    lua::{LuaCard, LuaPlayer},
    player::SharedPlayer,
};
use mlua::prelude::*;

pub struct Target {
    pub card: Option<SharedCard>,
    pub player: Option<SharedPlayer>,
}

impl Target {
    pub fn is_card(&self) -> bool {
        self.card.is_some()
    }
    pub fn is_player(&self) -> bool {
        self.player.is_some()
    }
}

impl From<SharedCard> for Target {
    fn from(value: SharedCard) -> Self {
        Target {
            card: Some(value),
            player: None,
        }
    }
}

impl From<SharedPlayer> for Target {
    fn from(value: SharedPlayer) -> Self {
        Target {
            card: None,
            player: Some(value),
        }
    }
}

impl From<Target> for Shared<Target> {
    fn from(value: Target) -> Self {
        Shared::<Target>::new(Mutex::new(value))
    }
}

pub struct LuaTarget {
    pub target: Shared<Target>,
}

impl LuaUserData for LuaTarget {
    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        // TODO: Add some common methods between cards and players.
        methods.add_method("is_card", |_, this, ()| {
            Ok(this.target.lock().unwrap().is_card())
        });
        methods.add_method("is_player", |_, this, ()| {
            Ok(this.target.lock().unwrap().is_player())
        });
        methods.add_method("as_card", |lua, this, ()| {
            if let Some(card) = &this.target.lock().unwrap().card {
                return Ok(<SharedCard as Into<LuaCard>>::into(card.clone())
                    .into_lua(lua)
                    .unwrap());
            }

            Ok(LuaNil)
        });
        methods.add_method("as_player", |lua, this, ()| {
            if let Some(player) = &this.target.lock().unwrap().player {
                return Ok(<SharedPlayer as Into<LuaPlayer>>::into(player.clone())
                    .into_lua(lua)
                    .unwrap());
            }

            Ok(LuaNil)
        });
    }
}

impl From<Shared<Target>> for LuaTarget {
    fn from(value: Shared<Target>) -> Self {
        Self { target: value }
    }
}
