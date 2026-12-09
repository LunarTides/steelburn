use std::{collections::HashMap, sync::Mutex};

use crate::{
    Shared,
    card::{AttackError, LuaCard, SharedCard},
    card_collection::CardCollection,
    game::SharedGame,
    player::{LuaPlayer, SharedPlayer},
    target::{LuaTarget, Target},
};
use mlua::prelude::*;
use serde_json::Value;
use ulid::Ulid;

#[derive(Clone, PartialEq, Eq)]
pub enum EventType {
    Attack,
}

#[derive(Clone)]
pub struct Event {
    pub event_type: EventType,
    pub cancelled: bool,
    data: HashMap<String, Value>,
    game: SharedGame,
}

impl Event {
    pub fn new_attack(
        game: SharedGame,
        attacker_hash: Option<Ulid>,
        attacker_starting_player: Option<bool>,
        target_hash: Option<Ulid>,
        target_starting_player: Option<bool>,
    ) -> Self {
        Self {
            event_type: EventType::Attack,
            cancelled: false,
            data: HashMap::from([
                (
                    "attacker_hash".into(),
                    serde_json::to_value(attacker_hash).unwrap(),
                ),
                (
                    "attacker_starting_player".into(),
                    serde_json::to_value(attacker_starting_player).unwrap(),
                ),
                (
                    "target_hash".into(),
                    serde_json::to_value(target_hash).unwrap(),
                ),
                (
                    "target_starting_player".into(),
                    serde_json::to_value(target_starting_player).unwrap(),
                ),
            ]),
            game,
        }
    }

    pub fn as_attack(&self) -> Option<AttackEvent> {
        if self.event_type != EventType::Attack {
            return None;
        }

        let mut attacker: Option<Target> = None;
        let mut target: Option<Target> = None;

        if let Some(attacker_hash) = self.data.get("attacker_hash")
            && !attacker_hash.is_null()
        {
            let attacker_hash: Ulid = serde_json::from_value(attacker_hash.clone()).unwrap();

            let game_lock = self.game.lock().unwrap();
            let cards = game_lock.get_cards();
            let atkr = cards.get_with_hash(attacker_hash).unwrap();
            attacker = Some(atkr.clone().into());
        }
        if let Some(target_hash) = self.data.get("target_hash")
            && !target_hash.is_null()
        {
            let target_hash: Ulid = serde_json::from_value(target_hash.clone()).unwrap();

            let game_lock = self.game.lock().unwrap();
            let cards = game_lock.get_cards();
            let trgt = cards.get_with_hash(target_hash).unwrap();
            target = Some(trgt.clone().into());
        }

        if let Some(attacker_starting_player) = self.data.get("attacker_starting_player")
            && !attacker_starting_player.is_null()
        {
            let attacker_starting_player: bool =
                serde_json::from_value(attacker_starting_player.clone()).unwrap();

            attacker = Some(if attacker_starting_player {
                self.game.lock().unwrap().player1.clone().into()
            } else {
                self.game.lock().unwrap().player2.clone().into()
            });
        }
        if let Some(target_starting_player) = self.data.get("target_starting_player")
            && !target_starting_player.is_null()
        {
            let target_starting_player: bool =
                serde_json::from_value(target_starting_player.clone()).unwrap();

            target = Some(if target_starting_player {
                self.game.lock().unwrap().player1.clone().into()
            } else {
                self.game.lock().unwrap().player2.clone().into()
            });
        }

        Some(AttackEvent {
            attacker: attacker?.into(),
            target: target?.into(),
        })
    }

    /// Locks all cards in the collection.
    pub fn broadcast(&self, cards: &CardCollection) -> LuaResult<Self> {
        let shared_event = Shared::<Self>::new(Mutex::new(self.clone()));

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
                    <SharedPlayer as Into<LuaPlayer>>::into(owner),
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
            Ok(this.event.lock().unwrap().as_attack().map_or_else(
                || LuaNil,
                |attack| {
                    let shared = Shared::<AttackEvent>::new(Mutex::new(attack));
                    let lua_event: LuaAttackEvent = shared.into();
                    lua_event.into_lua(lua).unwrap()
                },
            ))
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

impl AttackEvent {
    pub fn simulate(&self) -> (Target, Target, Result<(), AttackError>) {
        let attacker: Target;
        let target: Target;
        let success;

        let attacker_lock = self.attacker.lock().unwrap();
        let target_lock = self.target.lock().unwrap();

        match &*attacker_lock {
            Target::Card(attacker_card) => {
                // Attacker is card
                let shared_atk: SharedCard = attacker_card.lock().unwrap().perfect_clone().into();
                attacker = shared_atk.clone().into();

                match &*target_lock {
                    Target::Card(target_card) => {
                        // Target is card
                        let shared_tgt: SharedCard = target_card.lock().unwrap().clone().into();
                        target = shared_tgt.clone().into();

                        success = shared_atk
                            .lock()
                            .unwrap()
                            .attack_card(&mut shared_tgt.lock().unwrap());
                    }
                    Target::Player(target_player) => {
                        // Target is player
                        let shared_tgt: SharedPlayer = target_player.lock().unwrap().clone().into();
                        target = shared_tgt.clone().into();

                        success = shared_atk
                            .lock()
                            .unwrap()
                            .attack_player(&mut shared_tgt.lock().unwrap());
                    }
                }
            }
            Target::Player(player) => {
                // Attacker is player
                let shared_atk: SharedPlayer = player.lock().unwrap().clone().into();
                attacker = shared_atk.clone().into();

                match &*target_lock {
                    Target::Card(target_card) => {
                        // Target is card
                        let shared_tgt: SharedCard = target_card.lock().unwrap().clone().into();
                        target = shared_tgt.clone().into();

                        success = shared_atk
                            .lock()
                            .unwrap()
                            .attack_card(&mut shared_tgt.lock().unwrap());
                    }
                    Target::Player(target_player) => {
                        // Target is player
                        let shared_tgt: SharedPlayer = target_player.lock().unwrap().clone().into();
                        target = shared_tgt.clone().into();

                        success = shared_atk
                            .lock()
                            .unwrap()
                            .attack_player(&mut shared_tgt.lock().unwrap());
                    }
                }
            }
        }

        (attacker, target, success)
    }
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

    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("simulate", |lua, this, ()| {
            let (attacker, target, result) = this.event.lock().unwrap().simulate();

            let attacker = LuaTarget::from(Shared::<Target>::from(attacker));
            let target = LuaTarget::from(Shared::<Target>::from(target));

            let result = match result {
                Ok(()) => LuaNil,
                Err(err) => err.into_lua_err().into_lua(lua).unwrap(),
            };

            Ok((attacker, target, result))
        });
    }
}

impl From<Shared<AttackEvent>> for LuaAttackEvent {
    fn from(value: Shared<AttackEvent>) -> Self {
        Self { event: value }
    }
}
