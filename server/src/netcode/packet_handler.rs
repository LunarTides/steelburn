use std::net::SocketAddr;

use log::{Level, log};
use serde_json::json;
use ulid::Ulid;

use crate::{
    Cli,
    card::{LuaCard, SharedCard},
    card_collection::CardCollection,
    event::Event,
    game::SharedGame,
    netcode::{
        anticheat,
        games::Games,
        packet::{Packet, ResponsePacket},
        peer_map::PeerMap,
    },
    pack::PackCollection,
    player::{LuaPlayer, SharedPlayer},
    target::{Target, TargetType},
};

struct Info<'a> {
    cli: &'a Cli,
    peer_map: &'a PeerMap,
    games: &'a Games,
    game: SharedGame,
    peer: SocketAddr,
}

// TODO: Return a result.
pub fn handle_packet(
    cli: &Cli,
    peer_map: &PeerMap,
    games: &Games,
    peer: SocketAddr,
    response: ResponsePacket,
) {
    let Some(game) = games.get_game_from_peer(peer) else {
        log!(Level::Error, "Could not get game from peer.");
        return;
    };

    if !anticheat::check(&game, peer_map, peer, &response) {
        return;
    }

    let info = Info {
        cli,
        peer_map,
        games,
        game,
        peer,
    };

    if response.packet_type == "request_identity_verification"
        || response.packet_type == "verify_identity"
        || response.packet_type == "set_intention"
        || response.packet_type == "clear_intentions"
    {
        // Redirect to the opponent.
        send_to_opponent(&info, response);
        return;
    }
    if response.packet_type == "chat_message" {
        // Repeat to both players.
        send_to_players(&info, response);
        return;
    }

    if response.packet_type == "end_turn" {
        end_turn(&info, response);
        return;
    }
    if response.packet_type == "play_card" {
        play_card(&info, response);
        return;
    }
    if response.packet_type == "attack" {
        attack(&info, response);
        return;
    }

    // Cheats
    if cli.cheats {
        if response.packet_type == "cheat_get_packs" {
            cheat_get_packs(&info, response);
            return;
        }
        if response.packet_type == "cheat_new_card" {
            cheat_new_card(&info, response);
            return;
        }
        if response.packet_type == "cheat_set_mana" {
            cheat_set_mana(&info, response);
            return;
        }
        if response.packet_type == "cheat_end_turn" {
            cheat_end_turn(&info, response);
            return;
        }
    }

    // TODO: Handle unknown packets.
}

fn send_to_players(info: &Info, mut response: ResponsePacket) {
    // Repeat to both players.
    let game_lock = info.game.lock().unwrap();
    response.response_data.clone_from(&response.request_data);
    response.is_starting_player = game_lock.player1_peer == info.peer;
    game_lock.send_packet(response);
}

fn send_to_opponent(info: &Info, response: ResponsePacket) {
    // Redirect to the opponent.
    let game_lock = info.game.lock().unwrap();
    let player = game_lock.get_player_from_peer(info.peer).unwrap();
    let player_lock = player.lock().unwrap();

    let opponent = player_lock.get_opponent();
    drop(player_lock);
    let opponent_lock = opponent.lock().unwrap();

    // Turn into a regular packet so we don't include unneccessary information.
    let packet: Packet = response.into();
    opponent_lock.sink.unbounded_send(packet.into()).unwrap();
}

fn end_turn(info: &Info, mut response: ResponsePacket) {
    let mut game_lock = info.game.lock().unwrap();

    // Check if it's this player's turn.
    let is_player_turn = game_lock.current_player_peer == info.peer;
    if !is_player_turn {
        response.error = Some("It's not your turn.".into());

        let player = game_lock.get_player_from_peer(info.peer).unwrap();
        let mut player_lock = player.lock().unwrap();
        response.is_starting_player = player_lock.is_starting_player;
        // TODO: Is unwrap safe here?
        response.send_to(&mut player_lock).unwrap();
        return;
    }
    log!(
        Level::Debug,
        "Ending turn {} ({})",
        game_lock.turn,
        game_lock
            .get_current_player()
            .lock()
            .unwrap()
            .info
            .lock()
            .unwrap()
            .username
    );

    // Repeat packet to both clients.
    game_lock.end_turn(&mut Some(&mut response));
    game_lock.send_packet(response);
}

fn play_card(info: &Info, mut response: ResponsePacket) {
    let Some(hash_value) = response.request_data.get("hash") else {
        response.error = Some("'play_card' packet doesn't have a 'hash' data field.".into());

        let game_lock = info.game.lock().unwrap();
        let player = game_lock.get_player_from_peer(info.peer).unwrap();
        let mut player_lock = player.lock().unwrap();
        response.is_starting_player = player_lock.is_starting_player;
        // TODO: Is unwrap safe here?
        response.send_to(&mut player_lock).unwrap();
        return;
    };
    let Some(hash_string) = hash_value.as_str() else {
        response.error = Some("'play_card' packet 'hash' data field is not a string.".into());

        let game_lock = info.game.lock().unwrap();
        let player = game_lock.get_player_from_peer(info.peer).unwrap();
        let mut player_lock = player.lock().unwrap();
        response.is_starting_player = player_lock.is_starting_player;
        // TODO: Is unwrap safe here?
        response.send_to(&mut player_lock).unwrap();
        return;
    };
    let hash_ulid = match Ulid::from_string(hash_string) {
        Ok(hash_field) => hash_field,
        Err(err) => {
            response.error = Some(format!(
                "'play_card' packet 'hash' data field is not a proper Ulid. {err}"
            ));

            let game_lock = info.game.lock().unwrap();
            let player = game_lock.get_player_from_peer(info.peer).unwrap();
            let mut player_lock = player.lock().unwrap();
            response.is_starting_player = player_lock.is_starting_player;
            // TODO: Is unwrap safe here?
            response.send_to(&mut player_lock).unwrap();
            return;
        }
    };
    log!(Level::Debug, "Playing '{hash_value}'.");

    let mut target: Option<Target> = None;
    if let Some(target_value) = response.request_data.get("target") {
        let Some(target_string) = target_value.as_str() else {
            response.error = Some("'play_card' packet 'hash' data field is not a string.".into());

            let game_lock = info.game.lock().unwrap();
            let player = game_lock.get_player_from_peer(info.peer).unwrap();
            let mut player_lock = player.lock().unwrap();
            response.is_starting_player = player_lock.is_starting_player;
            // TODO: Is unwrap safe here?
            response.send_to(&mut player_lock).unwrap();
            return;
        };

        let Some(t) = Target::from_string(target_string, &info.game) else {
            response.error = Some(format!("No such target '{target_string}'"));

            let game_lock = info.game.lock().unwrap();
            let player = game_lock.get_player_from_peer(info.peer).unwrap();
            let mut player_lock = player.lock().unwrap();
            response.is_starting_player = player_lock.is_starting_player;
            // TODO: Is unwrap safe here?
            response.send_to(&mut player_lock).unwrap();
            return;
        };

        target = Some(t);
    }

    let game_lock = info.game.lock().unwrap();

    let is_player_turn = game_lock.current_player_peer == info.peer;
    if !is_player_turn {
        response.error = Some("It's not your turn.".into());

        let player = game_lock.get_player_from_peer(info.peer).unwrap();
        let mut player_lock = player.lock().unwrap();
        response.is_starting_player = player_lock.is_starting_player;
        // TODO: Is unwrap safe here?
        response.send_to(&mut player_lock).unwrap();
        return;
    }

    let player = game_lock.get_player_from_peer(info.peer).unwrap();
    drop(game_lock);
    let mut player_lock = player.lock().unwrap();

    // Target
    if let Some(card) = player_lock.hand.get_with_hash(hash_ulid).cloned() {
        let target_on_play = card.lock().unwrap().target_on_play.clone();
        if let Some(target_on_play) = target_on_play {
            let Some(target) = &target else {
                response.error =
                    Some("You have not selected a target to play this card on.".into());
                response.is_starting_player = player_lock.is_starting_player;
                // TODO: Is unwrap safe here?
                response.send_to(&mut player_lock).unwrap();
                return;
            };

            let error = match target_on_play {
                TargetType::All => "",
                TargetType::Players => match target {
                    Target::Card(_) => "You cannot select a card.",
                    Target::Player(_) => "",
                },
                TargetType::Minions => match target {
                    Target::Card(_) => "",
                    Target::Player(_) => "You cannot select a player.",
                },
                TargetType::EnemyMinions => match target {
                    Target::Card(target_card) => {
                        let is_starting_player = card.lock().unwrap().is_starting_player;
                        let target_is_starting_player =
                            target_card.lock().unwrap().is_starting_player;

                        if is_starting_player == target_is_starting_player {
                            "You cannot select a friendly card."
                        } else {
                            ""
                        }
                    }
                    Target::Player(_) => "You cannot select a player.",
                },
                TargetType::FriendlyMinions => match target {
                    Target::Card(target_card) => {
                        let is_starting_player = card.lock().unwrap().is_starting_player;
                        let target_is_starting_player =
                            target_card.lock().unwrap().is_starting_player;

                        if is_starting_player != target_is_starting_player {
                            "You cannot select an enemy card."
                        } else {
                            ""
                        }
                    }
                    Target::Player(_) => "You cannot select a player.",
                },
            };

            if !error.is_empty() {
                response.error = Some(error.into());
                response.is_starting_player = player_lock.is_starting_player;
                // TODO: Is unwrap safe here?
                response.send_to(&mut player_lock).unwrap();
                return;
            }
        }
    }

    let card = match player_lock.play_card(hash_ulid) {
        Err(err) => {
            response.error = Some(err.to_string());
            response.is_starting_player = player_lock.is_starting_player;
            // TODO: Is unwrap safe here?
            response.send_to(&mut player_lock).unwrap();
            return;
        }
        Ok(card) => card,
    };

    log!(
        Level::Debug,
        "Board for {}: {:?} ({})",
        player_lock.peer,
        player_lock.board,
        player_lock.board.len()
    );
    drop(player_lock);

    let mut card_lock = card.lock().unwrap();
    card_lock.target = target;

    // Run the `onplay` function on the lua side.
    if let Some(onplay) = &card_lock.onplay {
        let onplay = onplay.clone();
        drop(card_lock);

        // onplay
        //     .set_environment(game_lock.lua_vm.lua.globals())
        //     .unwrap();

        // FIXME: Local variables are shared between cards with the same id.
        if let Err(err) = onplay.call::<()>((
            <SharedCard as Into<LuaCard>>::into(card.clone()),
            <SharedPlayer as Into<LuaPlayer>>::into(player.clone()),
        )) {
            response.error = Some(err.to_string());

            let mut player_lock = player.lock().unwrap();
            response.is_starting_player = player_lock.is_starting_player;
            response.add_card("card", card);
            // TODO: Is unwrap safe here?
            response.send_to(&mut player_lock).unwrap();
            return;
        }
    } else {
        drop(card_lock);
    }

    let player_lock = player.lock().unwrap();
    // Repeat packet to both clients.
    response.is_starting_player = player_lock.is_starting_player;
    drop(player_lock);

    response.add_card("card", card);
    info.game.lock().unwrap().send_packet(response);
}

fn attack(info: &Info, mut response: ResponsePacket) {
    // {
    //   "attacker": "D74732473892" | "Player 1"
    //   "target": "D5443267842DF" | "Player 2"
    // }

    let Some(attacker) = response.request_data.get("attacker") else {
        response.error = Some("'attack' packet doesn't have an 'attacker' data field.".into());

        let game_lock = info.game.lock().unwrap();
        let player = game_lock.get_player_from_peer(info.peer).unwrap();
        let mut player_lock = player.lock().unwrap();
        response.is_starting_player = player_lock.is_starting_player;
        // TODO: Is unwrap safe here?
        response.send_to(&mut player_lock).unwrap();
        return;
    };
    let Some(attacker) = attacker.as_str() else {
        response.error = Some("'attack' packet 'attacker' data field is not a string.".into());

        let game_lock = info.game.lock().unwrap();
        let player = game_lock.get_player_from_peer(info.peer).unwrap();
        let mut player_lock = player.lock().unwrap();
        response.is_starting_player = player_lock.is_starting_player;
        // TODO: Is unwrap safe here?
        response.send_to(&mut player_lock).unwrap();
        return;
    };

    let Some(target) = response.request_data.get("target") else {
        response.error = Some("'attack' packet doesn't have a 'target' data field.".into());

        let game_lock = info.game.lock().unwrap();
        let player = game_lock.get_player_from_peer(info.peer).unwrap();
        let mut player_lock = player.lock().unwrap();
        response.is_starting_player = player_lock.is_starting_player;
        // TODO: Is unwrap safe here?
        response.send_to(&mut player_lock).unwrap();
        return;
    };
    let Some(target) = target.as_str() else {
        response.error = Some("'attack' packet 'target' data field is not a string.".into());

        let game_lock = info.game.lock().unwrap();
        let player = game_lock.get_player_from_peer(info.peer).unwrap();
        let mut player_lock = player.lock().unwrap();
        response.is_starting_player = player_lock.is_starting_player;
        // TODO: Is unwrap safe here?
        response.send_to(&mut player_lock).unwrap();
        return;
    };

    let game_lock = info.game.lock().unwrap();
    let is_player_turn = game_lock.current_player_peer == info.peer;
    if !is_player_turn {
        response.error = Some("It's not your turn.".into());

        let player = game_lock.get_player_from_peer(info.peer).unwrap();
        let mut player_lock = player.lock().unwrap();
        response.is_starting_player = player_lock.is_starting_player;
        // TODO: Is unwrap safe here?
        response.send_to(&mut player_lock).unwrap();
        return;
    }
    let is_player_1 = game_lock.is_peer_starting_player(info.peer);
    drop(game_lock);

    let attacker = get_player_or_card(info, response.clone(), is_player_1, attacker, "attacker");
    if attacker.is_none() {
        return;
    }
    let attacker = attacker.unwrap();

    let target = get_player_or_card(info, response.clone(), !is_player_1, target, "target");
    if target.is_none() {
        return;
    }
    let target = target.unwrap();

    if attacker == target {
        response.error = Some("The attacker cannot attack itself.".into());

        let game_lock = info.game.lock().unwrap();
        let player = game_lock.get_player_from_peer(info.peer).unwrap();
        let mut player_lock = player.lock().unwrap();
        response.is_starting_player = player_lock.is_starting_player;
        // TODO: Is unwrap safe here?
        response.send_to(&mut player_lock).unwrap();
        return;
    }

    match attacker {
        Target::Card(attacker_card) => {
            match target {
                Target::Card(target_card) => {
                    // TODO: Put this in a function? We kinda want this to happen every time an attack happens.
                    let event = Event::new_attack(
                        info.game.clone(),
                        Some(attacker_card.lock().unwrap().hash),
                        None,
                        Some(target_card.lock().unwrap().hash),
                        None,
                    );

                    let game_lock = info.game.lock().unwrap();
                    let cards = game_lock.get_cards();
                    drop(game_lock);
                    // TODO: Don't unwrap. Store lua error somehow.
                    let event = event.broadcast(&cards).unwrap();
                    if event.cancelled {
                        return;
                    }

                    let result = attacker_card
                        .lock()
                        .unwrap()
                        .attack_card(&mut target_card.lock().unwrap());
                    if let Err(err) = result {
                        response.error = Some(err.to_string());

                        let game_lock = info.game.lock().unwrap();
                        let player = game_lock.get_player_from_peer(info.peer).unwrap();
                        let mut player_lock = player.lock().unwrap();
                        response.is_starting_player = player_lock.is_starting_player;
                        // TODO: Is unwrap safe here?
                        response.send_to(&mut player_lock).unwrap();
                        return;
                    }
                }
                Target::Player(target_player) => {
                    // TODO: Put this in a function? We kinda want this to happen every time an attack happens.
                    let event = Event::new_attack(
                        info.game.clone(),
                        Some(attacker_card.lock().unwrap().hash),
                        None,
                        None,
                        Some(target_player.lock().unwrap().is_starting_player),
                    );

                    let game_lock = info.game.lock().unwrap();
                    let cards = game_lock.get_cards();
                    drop(game_lock);
                    // TODO: Don't unwrap. Store lua error somehow.
                    let event = event.broadcast(&cards).unwrap();
                    if event.cancelled {
                        return;
                    }

                    let result = attacker_card
                        .lock()
                        .unwrap()
                        .attack_player(&mut target_player.lock().unwrap());
                    if let Err(err) = result {
                        response.error = Some(err.to_string());

                        let game_lock = info.game.lock().unwrap();
                        let player = game_lock.get_player_from_peer(info.peer).unwrap();
                        let mut player_lock = player.lock().unwrap();
                        response.is_starting_player = player_lock.is_starting_player;
                        // TODO: Is unwrap safe here?
                        response.send_to(&mut player_lock).unwrap();
                        return;
                    }
                }
            }
        }
        Target::Player(attacker_player) => {
            if attacker_player.lock().unwrap().peer != info.peer {
                response.error = Some("You cannot attack using your opponent's hero.".into());

                let game_lock = info.game.lock().unwrap();
                let player = game_lock.get_player_from_peer(info.peer).unwrap();
                let mut player_lock = player.lock().unwrap();
                response.is_starting_player = player_lock.is_starting_player;
                // TODO: Is unwrap safe here?
                response.send_to(&mut player_lock).unwrap();
                return;
            }

            match target {
                Target::Card(target_card) => {
                    let result = attacker_player
                        .lock()
                        .unwrap()
                        .attack_card(&mut target_card.lock().unwrap());
                    if let Err(err) = result {
                        response.error = Some(err.to_string());

                        let game_lock = info.game.lock().unwrap();
                        let player = game_lock.get_player_from_peer(info.peer).unwrap();
                        let mut player_lock = player.lock().unwrap();
                        response.is_starting_player = player_lock.is_starting_player;
                        // TODO: Is unwrap safe here?
                        response.send_to(&mut player_lock).unwrap();
                        return;
                    }
                }
                Target::Player(target_player) => {
                    let result = attacker_player
                        .lock()
                        .unwrap()
                        .attack_player(&mut target_player.lock().unwrap());
                    if let Err(err) = result {
                        response.error = Some(err.to_string());

                        let game_lock = info.game.lock().unwrap();
                        let player = game_lock.get_player_from_peer(info.peer).unwrap();
                        let mut player_lock = player.lock().unwrap();
                        response.is_starting_player = player_lock.is_starting_player;
                        // TODO: Is unwrap safe here?
                        response.send_to(&mut player_lock).unwrap();
                        return;
                    }
                }
            }
        }
    }

    let game_lock = info.game.lock().unwrap();
    let player = game_lock.get_player_from_peer(info.peer).unwrap();
    let player_lock = player.lock().unwrap();
    // Repeat packet to both clients.
    response.is_starting_player = player_lock.is_starting_player;
    drop(player_lock);

    game_lock.send_packet(response);
}

fn get_player_or_card(
    info: &Info,
    mut response: ResponsePacket,
    player1: bool,
    string: &str,
    packet_key: &str,
) -> Option<Target> {
    let target;

    if let Ok(hash) = Ulid::from_string(string) {
        let game_lock = info.game.lock().unwrap();
        let player = if player1 {
            game_lock.player1.clone()
        } else {
            game_lock.player2.clone()
        };
        let player_lock = player.lock().unwrap();

        target = if let Some(card) = player_lock.board.get_with_hash(hash) {
            Some(card.clone().into())
        } else {
            drop(player_lock);

            let player = game_lock.get_player_from_peer(info.peer).unwrap();
            let mut player_lock = player.lock().unwrap();
            response.error = Some(format!(
                "That {packet_key} is not on your board. ('attack' packet '{packet_key}' data field was not found on the board.)"
            ));
            response.is_starting_player = player_lock.is_starting_player;
            // TODO: Is unwrap safe here?
            response.send_to(&mut player_lock).unwrap();
            return None;
        }
    } else if string.starts_with("Player ") {
        let Some(player_index) = string.split("Player ").nth(1) else {
            response.error = Some(format!(
                "'attack' packet '{packet_key}' data field no such player '{string}'.",
            ));

            let game_lock = info.game.lock().unwrap();
            let player = game_lock.get_player_from_peer(info.peer).unwrap();
            let mut player_lock = player.lock().unwrap();
            response.is_starting_player = player_lock.is_starting_player;
            // TODO: Is unwrap safe here?
            response.send_to(&mut player_lock).unwrap();
            return None;
        };

        let game_lock = info.game.lock().unwrap();
        if player_index == "1" {
            target = Some(game_lock.player1.clone().into());
        } else if player_index == "2" {
            target = Some(game_lock.player2.clone().into());
        } else {
            response.error = Some(format!(
                "'attack' packet '{packet_key}' data field no such player '{string}'."
            ));

            let player = game_lock.get_player_from_peer(info.peer).unwrap();
            let mut player_lock = player.lock().unwrap();
            response.is_starting_player = player_lock.is_starting_player;
            // TODO: Is unwrap safe here?
            response.send_to(&mut player_lock).unwrap();
            return None;
        }
    } else {
        response.error = Some(format!(
            "'attack' packet '{packet_key}' data field '{string}' is not a valid target."
        ));

        let game_lock = info.game.lock().unwrap();
        let player = game_lock.get_player_from_peer(info.peer).unwrap();
        let mut player_lock = player.lock().unwrap();
        response.is_starting_player = player_lock.is_starting_player;
        // TODO: Is unwrap safe here?
        response.send_to(&mut player_lock).unwrap();
        return None;
    }

    target
}

fn cheat_get_packs(info: &Info, mut response: ResponsePacket) {
    let mut game_lock = info.game.lock().unwrap();
    game_lock.packs = match PackCollection::discover("../packs".into()) {
        Ok(packs) => packs,
        Err(err) => {
            response.error = Some(err.to_string());

            let player = game_lock.get_player_from_peer(info.peer).unwrap();
            let mut player_lock = player.lock().unwrap();
            response.is_starting_player = player_lock.is_starting_player;
            // TODO: Is unwrap safe here?
            response.send_to(&mut player_lock).unwrap();
            return;
        }
    };

    let packs = game_lock.packs.lock();
    response.response_data.insert("packs".into(), json!(packs));

    let player = game_lock.get_player_from_peer(info.peer).unwrap();
    let mut player_lock = player.lock().unwrap();
    response.is_starting_player = player_lock.is_starting_player;
    // TODO: Is unwrap safe here?
    response.send_to(&mut player_lock).unwrap();
}

fn cheat_new_card(info: &Info, mut response: ResponsePacket) {
    let Some(author) = response.request_data.get("author") else {
        log!(
            Level::Error,
            "'cheat_new_card' packet doesn't have an 'author' data field."
        );
        return;
    };
    let Some(author) = author.as_str() else {
        log!(
            Level::Error,
            "'cheat_new_card' packet 'author' data field is not a string."
        );
        return;
    };

    let Some(pack_name) = response.request_data.get("pack") else {
        log!(
            Level::Error,
            "'cheat_new_card' packet doesn't have a 'pack' data field."
        );
        return;
    };
    let Some(pack_name) = pack_name.as_str() else {
        log!(
            Level::Error,
            "'cheat_new_card' packet 'pack' data field is not a string."
        );
        return;
    };

    let Some(card_id) = response.request_data.get("id") else {
        log!(
            Level::Error,
            "'cheat_new_card' packet doesn't have an 'id' data field."
        );
        return;
    };
    let Some(card_id) = card_id.as_str() else {
        log!(
            Level::Error,
            "'cheat_new_card' packet 'id' data field is not a string."
        );
        return;
    };

    let game_lock = info.game.lock().unwrap();
    let Some(pack) = game_lock.packs.get_pack(author, pack_name) else {
        response.error = Some("No such pack exists.".into());

        let player = game_lock.get_player_from_peer(info.peer).unwrap();
        let mut player_lock = player.lock().unwrap();
        response.is_starting_player = player_lock.is_starting_player;
        // TODO: Is unwrap safe here?
        response.send_to(&mut player_lock).unwrap();
        return;
    };
    let pack_lock = pack.lock().unwrap();

    let player = game_lock.get_player_from_peer(info.peer).unwrap();
    let Some(card) = pack_lock.cards.get_with_id(card_id, Some(&player)) else {
        response.error = Some(format!("No card with id '{card_id}' in this pack."));

        let mut player_lock = player.lock().unwrap();
        response.is_starting_player = player_lock.is_starting_player;
        // TODO: Is unwrap safe here?
        response.send_to(&mut player_lock).unwrap();
        return;
    };

    let card = &card.lock().unwrap().clone().into();
    drop(pack_lock);

    let mut player_lock = player.lock().unwrap();
    player_lock.add_to_hand(card);
    response.send_new_cards_packet(
        &mut player_lock,
        &CardCollection::from_vec(vec![card.clone()]),
    );
}

fn cheat_set_mana(info: &Info, response: ResponsePacket) {
    let Some(is_starting_player) = response.request_data.get("is_starting_player") else {
        log!(
            Level::Error,
            "'cheat_set_mana' packet doesn't have an 'is_starting_player' data field."
        );
        return;
    };
    let Some(is_starting_player) = is_starting_player.as_bool() else {
        log!(
            Level::Error,
            "'cheat_set_mana' packet 'is_starting_player' data field is not a boolean."
        );
        return;
    };

    let Some(mana) = response.request_data.get("mana") else {
        log!(
            Level::Error,
            "'cheat_set_mana' packet doesn't have a 'mana' data field."
        );
        return;
    };
    let Some(mana) = mana.as_i64() else {
        log!(
            Level::Error,
            "'cheat_set_mana' packet 'mana' data field is not a number."
        );
        return;
    };
    let Ok(mana) = mana.try_into() else {
        log!(
            Level::Error,
            "'cheat_set_mana' packet 'mana' data field is not a valid number."
        );
        return;
    };

    let game_lock = info.game.lock().unwrap();
    let player = if is_starting_player {
        game_lock.player1.clone()
    } else {
        game_lock.player2.clone()
    };

    player.lock().unwrap().set_mana(mana);
    player.lock().unwrap().set_empty_mana(mana);
    game_lock.send_packet(response);
}

fn cheat_end_turn(info: &Info, mut response: ResponsePacket) {
    let mut game_lock = info.game.lock().unwrap();
    // Repeat packet to both clients.
    response.packet_type = "end_turn".into();
    game_lock.end_turn(&mut Some(&mut response));
    game_lock.send_packet(response);
}
