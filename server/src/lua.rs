use mlua::prelude::*;
use mlua::{Lua, Result};

use crate::card::{Card, LuaCard, SharedCard};
use crate::player::LuaPlayer;

#[derive(Debug, Default, Clone)]
pub struct LuaVM {
    pub lua: Lua,
}

impl LuaVM {
    pub fn start() -> Result<Self> {
        let lua = Lua::new();
        lua.sandbox(true)?;

        Ok(Self { lua })
    }

    pub fn prepare_for_card(&self, card: LuaCard, owner: LuaPlayer) -> Result<()> {
        let globals = self.lua.globals();
        // FIXME: For some ungodly reason, this doesn't work.
        // globals.set("card", card)?;
        globals.set("self", card)?;
        globals.set("owner", owner)?;

        Ok(())
    }

    pub fn prepare_for_resource(&self) -> Result<()> {
        let globals = self.lua.globals();

        let card = LuaCard::from(SharedCard::from(Card::default()));
        globals.set("card", card)?;

        Ok(())
    }
}
