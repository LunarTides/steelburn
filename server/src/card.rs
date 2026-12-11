use mlua::FromLua;
use mlua::Lua;
use mlua::prelude::*;
use serde::Deserialize;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::error::Error;
use std::{fmt::Display, sync::Mutex};
use ulid::Ulid;

use crate::Shared;
use crate::lua::LuaVM;
use crate::player::LuaPlayer;
use crate::player::Player;
use crate::player::SharedPlayer;
use crate::target::LuaTarget;
use crate::target::Target;
use crate::target::TargetType;

#[derive(Debug, Default, Serialize, Clone, PartialEq, Eq)]
pub enum Location {
    #[default]
    Oblivion,
    Deck,
    Hand,
    Board,
}

#[derive(Debug, Default, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub enum Type {
    #[default]
    Minion,
    Spell,
}
impl FromLua for Type {
    fn from_lua(value: LuaValue, lua: &Lua) -> LuaResult<Self> {
        let card_type = value.to_string()?;

        // serde_json::from_str::<Self>(&card_type).or_else(|x| Err(LuaError::runtime(x.to_string())))

        match card_type.to_lowercase().as_str() {
            "minion" => Ok(Self::Minion),
            "spell" => Ok(Self::Spell),
            unknown => Err(LuaError::runtime(format!("No such card type: '{unknown}'"))),
        }
    }
}
impl IntoLua for Type {
    fn into_lua(self, lua: &Lua) -> LuaResult<LuaValue> {
        match self {
            Self::Minion => Ok(LuaValue::String(lua.create_string("minion").unwrap())),
            Self::Spell => Ok(LuaValue::String(lua.create_string("spell").unwrap())),
        }
    }
}

pub type SharedCard = Shared<Card>;

impl From<Card> for SharedCard {
    fn from(value: Card) -> Self {
        Self::new(Mutex::new(value))
    }
}

#[derive(Debug, Default, Serialize)]
pub struct Card {
    #[serde(skip)]
    /// The player who owns this card.
    pub owner: Option<SharedPlayer>,
    /// Whether or not this card is owned by the starting player.
    pub is_starting_player: bool,
    pub name: String,
    pub cost: i32,
    pub text: String,
    pub id: String,
    #[serde(rename = "type")]
    pub card_type: Type,
    pub location: Location,
    #[serde(skip)]
    pub onplay: Option<LuaFunction>,
    #[serde(skip)]
    pub event: Option<LuaFunction>,
    pub hash: Ulid,
    #[serde(skip)]
    /// Whether or not this card has been sent to the starting player's client.
    pub has_sent_to_player1: bool,
    #[serde(skip)]
    /// Whether or not this card has been sent to the coin player's client.
    pub has_sent_to_player2: bool,
    #[serde(skip)]
    /// Field that have changed since the last packet.
    pub changes: HashMap<String, Value>,
    #[serde(skip)]
    pub lua_vm: LuaVM,

    pub attack: i64,
    pub health: i64,
    pub exhausted: bool,
    pub target_on_play: Option<TargetType>,
    #[serde(skip)]
    pub target: Option<Target>,
}

impl Display for Card {
    #[allow(clippy::significant_drop_tightening)]
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = self.get_owner_name();
        write!(
            f,
            "{} belonging to {}",
            self.name,
            name.unwrap_or_else(|| "Nobody".into())
        )
    }
}

impl Clone for Card {
    fn clone(&self) -> Self {
        let mut clone = self.perfect_clone();
        clone.hash = Ulid::generate();
        clone.has_sent_to_player1 = false;
        clone.has_sent_to_player2 = false;
        clone.changes = HashMap::new();
        clone.exhausted = true;
        clone
    }
}

impl FromLua for Card {
    fn from_lua(value: LuaValue, lua: &Lua) -> LuaResult<Self> {
        let c = value.as_userdata().unwrap();

        let name = c.get::<String>("name").unwrap();
        let card_type = c.get::<Type>("type").unwrap();
        let cost = c.get::<i32>("cost").unwrap_or_default();
        let text = c.get::<String>("text").unwrap_or_else(|_| String::new());
        let id = c.get::<String>("id").unwrap_or_else(|_| name.clone());
        let onplay = c.get::<LuaFunction>("onplay").ok();
        let event = c.get::<LuaFunction>("event").ok();

        let attack = c.get::<i64>("attack").unwrap_or_default();
        let health = c.get::<i64>("health").unwrap_or_default();

        let target_on_play = c
            .get::<Option<TargetType>>("target_on_play")
            .unwrap_or_default();

        Ok(Self {
            name,
            card_type,
            cost,
            text,
            id,
            onplay,
            event,
            attack,
            health,
            target_on_play,
            hash: Ulid::generate(),
            ..Default::default()
        })
    }
}

impl Card {
    /// Creates a new card from a lua file.
    pub fn parse_from_file_content(file_content: String, file_name: String) -> LuaResult<Self> {
        let lua_vm = LuaVM::start()?;
        lua_vm.prepare_for_resource()?;

        lua_vm.lua.load(file_content).set_name(file_name).exec()?;
        let mut card: Self = lua_vm.lua.globals().get("card")?;
        card.lua_vm = lua_vm;

        Ok(card)
    }
    /// Locks both cards.
    pub fn is_equal(a: SharedCard, b: SharedCard) -> bool {
        let a_hash = a.lock().unwrap().hash;
        let b_hash = b.lock().unwrap().hash;
        a_hash == b_hash
    }

    // TODO: Replace with enchantments?
    pub fn set_name(&mut self, name: String) {
        if self.name == name {
            return;
        }
        self.name.clone_from(&name);
        self.changes.insert("name".into(), name.into());
    }
    pub fn set_cost(&mut self, cost: i32) {
        if self.cost == cost {
            return;
        }
        self.cost = cost;
        self.changes.insert("cost".into(), cost.into());
    }
    pub fn set_text(&mut self, text: String) {
        if self.text == text {
            return;
        }
        self.text.clone_from(&text);
        self.changes.insert("text".into(), text.into());
    }
    pub fn set_type(&mut self, card_type: Type) {
        if self.card_type == card_type {
            return;
        }
        self.card_type.clone_from(&card_type);
        self.changes
            .insert("type".into(), serde_json::to_value(card_type).unwrap());
    }
    pub fn set_location(&mut self, location: Location) {
        if self.location == location {
            return;
        }
        self.location = location.clone();
        self.changes
            .insert("location".into(), serde_json::to_value(location).unwrap());
    }
    pub fn set_attack(&mut self, attack: i64) {
        if self.attack == attack {
            return;
        }
        self.attack = attack;
        self.changes.insert("attack".into(), attack.into());
    }
    pub fn set_health(&mut self, health: i64) {
        if self.health == health {
            return;
        }
        self.health = health;
        self.changes.insert("health".into(), health.into());

        if self.health <= 0 {
            self.destroy();
        }
    }
    pub fn set_exhausted(&mut self, exhausted: bool) {
        if self.exhausted == exhausted {
            return;
        }
        self.exhausted = exhausted;
        self.changes.insert("exhausted".into(), exhausted.into());
    }
    pub fn set_target_on_play(&mut self, target_on_play: Option<TargetType>) {
        if self.target_on_play == target_on_play {
            return;
        }
        self.target_on_play.clone_from(&target_on_play);
        self.changes.insert(
            "target_on_play".into(),
            serde_json::to_value(target_on_play).unwrap(),
        );
    }

    /// Returns the name of the owner, if the card has an owner. This locks the owner mutex.
    pub fn get_owner_name(&self) -> Option<String> {
        let owner_clone = self.owner.clone()?;
        let owner_lock = owner_clone.lock().unwrap();
        let info_lock = owner_lock.info.lock().unwrap();
        Some(info_lock.username.clone())
    }

    pub fn perfect_clone(&self) -> Self {
        Self {
            is_starting_player: self.is_starting_player,
            name: self.name.clone(),
            cost: self.cost,
            text: self.text.clone(),
            id: self.id.clone(),
            owner: self.owner.clone(),
            card_type: self.card_type.clone(),
            location: self.location.clone(),
            onplay: self.onplay.clone(),
            event: self.event.clone(),
            hash: self.hash,
            has_sent_to_player1: self.has_sent_to_player1,
            has_sent_to_player2: self.has_sent_to_player2,
            changes: self.changes.clone(),
            lua_vm: self.lua_vm.clone(),
            attack: self.attack,
            health: self.health,
            exhausted: self.exhausted,
            target_on_play: self.target_on_play.clone(),
            target: self.target.clone(),
        }
    }

    /// Removes the card from wherever it is.
    ///
    /// This tries removing the card from the owner's hand, deck, and board. This locks the owner mutex.
    pub fn remove_from_location(&self) {
        let Some(owner) = &self.owner else {
            return;
        };

        let mut owner_lock = owner.lock().unwrap();
        owner_lock.hand.erase(self);
        owner_lock.deck.erase(self);
        owner_lock.board.erase(self);
    }

    /// Assigns this card a new random hash.
    pub fn randomize_hash(&mut self) {
        self.hash = Ulid::generate();
    }

    pub fn destroy(&mut self) {
        self.set_location(Location::Oblivion);
    }

    pub const fn is_dead(&self) -> bool {
        self.health <= 0
    }

    /// Locks both players.
    pub fn attack_card(&mut self, target: &mut Self) -> Result<(), AttackError> {
        if self.exhausted {
            return Err(AttackError::Exhausted);
        }

        // Trade blows.
        // NOTE: Wrap for funsies :)
        self.set_health(self.health.wrapping_sub(target.attack));
        target.set_health(target.health.wrapping_sub(self.attack));

        self.set_exhausted(true);
        Ok(())
    }
    pub fn attack_player(&mut self, target: &mut Player) -> Result<(), AttackError> {
        if self.exhausted {
            return Err(AttackError::Exhausted);
        }

        target.set_health(target.health.wrapping_sub(self.attack));

        self.set_exhausted(true);
        Ok(())
    }
}

#[derive(Debug)]
pub enum AttackError {
    Exhausted,
    NoAttack,
}

impl Display for AttackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Exhausted => write!(
                f,
                "The attacker is exhausted. It cannot attack until next turn."
            ),
            Self::NoAttack => write!(f, "The attacker has no attack power."),
        }
    }
}

impl Error for AttackError {}

impl PartialEq for Card {
    fn eq(&self, other: &Self) -> bool {
        self.hash == other.hash
    }
}

pub struct LuaCard {
    pub card: SharedCard,
}

impl LuaUserData for LuaCard {
    fn add_fields<F: LuaUserDataFields<Self>>(fields: &mut F) {
        // TODO: Add hash
        // fields.add_field_method_get("hash", |_, this| Ok(this.card.lock().unwrap().hash));
        // TODO: Add location
        // fields.add_field_method_get("location", |_, this| Ok(this.card.lock().unwrap().location));
        // fields.add_field_method_set("location", |_, this| { ...; Ok() });

        fields.add_field_method_get("name", |_, this| Ok(this.card.lock().unwrap().name.clone()));
        fields.add_field_method_set("name", |_, this, val| {
            this.card.lock().unwrap().set_name(val);
            Ok(())
        });

        fields.add_field_method_get("cost", |_, this| Ok(this.card.lock().unwrap().cost));
        fields.add_field_method_set("cost", |_, this, val| {
            this.card.lock().unwrap().set_cost(val);
            Ok(())
        });

        fields.add_field_method_get("text", |_, this| Ok(this.card.lock().unwrap().text.clone()));
        fields.add_field_method_set("text", |_, this, val| {
            this.card.lock().unwrap().set_text(val);
            Ok(())
        });

        fields.add_field_method_get("type", |_, this| {
            Ok(this.card.lock().unwrap().card_type.clone())
        });
        fields.add_field_method_set("type", |_, this, val| {
            this.card.lock().unwrap().set_type(val);
            Ok(())
        });

        fields.add_field_method_get("onplay", |_, this| {
            Ok(this.card.lock().unwrap().onplay.clone())
        });
        fields.add_field_method_set("onplay", |_, this, val| {
            this.card.lock().unwrap().onplay = Some(val);
            Ok(())
        });
        fields.add_field_method_get("event", |_, this| {
            Ok(this.card.lock().unwrap().event.clone())
        });
        fields.add_field_method_set("event", |_, this, val| {
            this.card.lock().unwrap().event = Some(val);
            Ok(())
        });

        fields.add_field_method_get("owner", |_, this| {
            this.card.lock().unwrap().owner.as_ref().map_or_else(
                || Err(LuaError::runtime("This card doesn't have an owner.")),
                |owner| Ok(<SharedPlayer as Into<LuaPlayer>>::into(owner.clone())),
            )
        });

        fields.add_field_method_get("attack", |_, this| Ok(this.card.lock().unwrap().attack));
        fields.add_field_method_set("attack", |_, this, val| {
            this.card.lock().unwrap().set_attack(val);
            Ok(())
        });
        fields.add_field_method_get("health", |_, this| Ok(this.card.lock().unwrap().health));
        fields.add_field_method_set("health", |_, this, val| {
            this.card.lock().unwrap().set_health(val);
            Ok(())
        });

        fields.add_field_method_get("dead", |_, this| Ok(this.card.lock().unwrap().is_dead()));
        fields.add_field_method_get("is_in_hand", |_, this| {
            Ok(this.card.lock().unwrap().location == Location::Hand)
        });
        fields.add_field_method_get("is_on_board", |_, this| {
            Ok(this.card.lock().unwrap().location == Location::Board)
        });
        fields.add_field_method_get("is_in_deck", |_, this| {
            Ok(this.card.lock().unwrap().location == Location::Deck)
        });

        fields.add_field_method_get("target_on_play", |lua, this| {
            Ok(this
                .card
                .lock()
                .unwrap()
                .target_on_play
                .clone()
                .into_lua(lua)
                .unwrap())
        });
        fields.add_field_method_set("target_on_play", |_, this, val| {
            this.card.lock().unwrap().set_target_on_play(val);
            Ok(())
        });
        fields.add_field_method_get("target", |lua, this| {
            this.card.lock().unwrap().target.as_ref().map_or_else(
                || Ok(LuaNil),
                |owner| {
                    Ok(<Target as Into<LuaTarget>>::into(owner.clone())
                        .into_lua(lua)
                        .unwrap())
                },
            )
        });
        // fields.add_field_method_set("target", |_, this, val| {
        //     this.card.lock().unwrap().target = val;
        //     Ok(())
        // });
    }
}

impl From<SharedCard> for LuaCard {
    fn from(value: SharedCard) -> Self {
        Self { card: value }
    }
}
