use std::{collections::HashMap, sync::Mutex};

use crate::{
    Shared,
    card::SharedCard,
    card_collection::CardCollection,
    lua::{LuaCard, LuaPlayer},
    player::SharedPlayer,
    target::{LuaTarget, Target},
};
use mlua::prelude::*;
use serde_json::Value;
use ulid::Ulid;

#[derive(Default, Clone, PartialEq, Eq)]
pub enum EventType {
    #[default]
    Attack,
}

#[derive(Default, Clone)]
pub struct Event {
    pub event_type: EventType,
    pub cancelled: bool,
    data: HashMap<String, Value>,
}

impl Event {
    pub fn new_attack(attacker_hash: Ulid, target_hash: Ulid) -> Self {
        Self {
            event_type: EventType::Attack,
            data: HashMap::from([
                (
                    "attacker_hash".into(),
                    serde_json::to_value(attacker_hash).unwrap(),
                ),
                (
                    "target_hash".into(),
                    serde_json::to_value(target_hash).unwrap(),
                ),
            ]),
            ..Default::default()
        }
    }

    pub fn as_attack(&self) -> Option<AttackEvent> {
        if self.event_type != EventType::Attack {
            return None;
        }

        let attacker_hash = self.data.get("attacker_hash").unwrap();
        let attacker_hash: Ulid = serde_json::from_value(*attacker_hash).unwrap();
        let target_hash = self.data.get("attacker_hash").unwrap();
        let target_hash: Ulid = serde_json::from_value(*target_hash).unwrap();

        // TODO: Add card register (all cards in the current game)

        Some(AttackEvent {
            attacker: Shared::<Target>::new(Mutex::new()),
            target: Shared::<Target>::new(Mutex::new()),
        })
    }

    /// Locks all cards in the collection.
    pub fn run(&self, cards: &CardCollection) -> LuaResult<Self> {
        let shared_event = Shared::<Event>::new(Mutex::new(self.clone()));

        // Call card method on all cards except the specified card
        for card in cards {
            let card_lock = card.lock().unwrap();
            let Some(owner) = card_lock.owner.clone() else {
                continue;
            };

            // Run the `onplay` function on the lua side.
            if let Some(event) = &card_lock.event {
                let event = event.clone();
                drop(card_lock);

                // onplay
                //     .set_environment(game_lock.lua_vm.lua.globals())
                //     .unwrap();

                let lua_event: LuaEvent = shared_event.clone().into();

                // FIXME: Local variables are shared between cards with the same id.
                event.call::<()>((
                    <SharedCard as Into<LuaCard>>::into(card.clone()),
                    <SharedPlayer as Into<LuaPlayer>>::into(owner.clone()),
                    lua_event,
                ))?;
            } else {
                drop(card_lock);
            }
        }

        Ok(shared_event.lock().unwrap().clone())
    }
}

pub struct LuaEvent {
    pub event: Shared<Event>,
}

impl LuaUserData for LuaEvent {
    fn add_fields<F: LuaUserDataFields<Self>>(fields: &mut F) {
        // TODO: Implement
        // fields.add_field_method_get("type", |_, this| Ok(this.event.lock().unwrap().event_type));
        // fields.add_field_method_set("type", |_, this, val| {
        //     this.event.lock().unwrap().event_type = val;
        //     Ok(())
        // });

        fields.add_field_method_get("cancelled", |_, this| {
            Ok(this.event.lock().unwrap().cancelled)
        });
        fields.add_field_method_set("cancelled", |_, this, val| {
            this.event.lock().unwrap().cancelled = val;
            Ok(())
        });
    }

    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        // TODO: Set animation.
        methods.add_method("cancel", |_, this, ()| {
            this.event.lock().unwrap().cancelled = true;
            Ok(())
        });
        methods.add_method("as_attack", |lua, this, ()| {
            Ok(match this.event.lock().unwrap().as_attack() {
                Some(attack) => {
                    let shared = Shared::<AttackEvent>::new(Mutex::new(attack));
                    let lua_event: LuaAttackEvent = shared.into();
                    lua_event.into_lua(lua).unwrap()
                }
                None => LuaNil,
            })
        });
    }
}

impl From<Shared<Event>> for LuaEvent {
    fn from(value: Shared<Event>) -> Self {
        Self { event: value }
    }
}

pub struct AttackEvent {
    pub attacker: Shared<Target>,
    pub target: Shared<Target>,
}

pub struct LuaAttackEvent {
    pub event: Shared<AttackEvent>,
}

impl LuaUserData for LuaAttackEvent {
    fn add_fields<F: LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("attacker", |_, this| {
            Ok(<Shared<Target> as Into<LuaTarget>>::into(
                this.event.lock().unwrap().attacker.clone(),
            ))
        });
        fields.add_field_method_get("target", |_, this| {
            Ok(<Shared<Target> as Into<LuaTarget>>::into(
                this.event.lock().unwrap().target.clone(),
            ))
        });
    }
}

impl From<Shared<AttackEvent>> for LuaAttackEvent {
    fn from(value: Shared<AttackEvent>) -> Self {
        Self { event: value }
    }
}
