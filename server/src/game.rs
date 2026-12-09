use std::{collections::HashMap, net::SocketAddr, sync::Mutex};

use log::{Level, log};
use ulid::Ulid;

use crate::{
    Shared,
    card::SharedCard,
    card_collection::CardCollection,
    netcode::{
        net::{SharedPlayerInfo, Tx},
        packet::ResponsePacket,
        peer_map::PeerMap,
    },
    pack::PackCollection,
    player::{Player, SharedPlayer},
};

pub type SharedGame = Shared<Game>;

#[derive(Debug)]
pub struct Game {
    pub id: Ulid,
    pub running: bool,
    pub player1: SharedPlayer,
    pub player1_peer: SocketAddr,
    pub player2: SharedPlayer,
    pub player2_peer: SocketAddr,
    pub turn: u64,
    pub current_player_peer: SocketAddr,
    pub packs: PackCollection,
    pub peer_map: PeerMap,
}

impl Game {
    pub fn new(
        packs: PackCollection,
        peer_map: PeerMap,
        player1_peer: SocketAddr,
        player1_sink: Tx,
        player1_info: SharedPlayerInfo,
        player2_peer: SocketAddr,
        player2_sink: Tx,
        player2_info: SharedPlayerInfo,
    ) -> Self {
        let player1 = SharedPlayer::new(Mutex::new(Player::new(
            player1_peer,
            player1_sink,
            true,
            player1_info,
        )));
        let player2 = SharedPlayer::new(Mutex::new(Player::new(
            player2_peer,
            player2_sink,
            false,
            player2_info,
        )));

        player1
            .lock()
            .unwrap()
            .set_opponent(player2.clone(), player2_peer);
        player2
            .lock()
            .unwrap()
            .set_opponent(player1.clone(), player1_peer);

        Self {
            player1,
            player1_peer,
            player2,
            player2_peer,
            id: Ulid::generate(),
            running: true,
            turn: 0,
            current_player_peer: player1_peer,
            packs,
            peer_map,
        }
    }

    /// Returns the player associated with a peer. (IP-address of the WebSocket client.)
    pub fn get_player_from_peer(&self, peer: SocketAddr) -> Option<SharedPlayer> {
        if self.player1_peer == peer {
            return Some(self.player1.clone());
        } else if self.player2_peer == peer {
            return Some(self.player2.clone());
        }

        None
    }

    /// Returns if the peer is the starting player.
    pub fn is_peer_starting_player(&self, peer: SocketAddr) -> bool {
        self.player1_peer == peer
    }

    /// Locks both players.
    pub fn get_cards(&self) -> CardCollection {
        let mut cards = CardCollection::new();
        cards.extend(&self.player1.lock().unwrap().get_cards());
        cards.extend(&self.player2.lock().unwrap().get_cards());
        cards
    }

    /// Sends a packet to both connected clients.
    /// This locks both player mutexes.
    /// This locks all cards in the players' hand, deck, board, etc.
    pub fn send_packet(&self, mut packet: ResponsePacket) {
        let peers = [self.player1_peer, self.player2_peer];

        // TODO: Is unwrap safe here?
        let map_peers = self.peer_map.get().unwrap();
        let mappings = map_peers
            .iter()
            .filter(|(addr, _)| peers.contains(addr))
            .map(|(addr, (_, sink))| (sink, self.get_player_from_peer(*addr)));

        for (sink, player) in mappings {
            // TODO: Is unwrap safe here?
            packet.send_to_option_shared(sink, player).unwrap();
        }
    }

    pub fn start_game(&self, response: &mut Option<&mut ResponsePacket>) {
        let mut player1 = self.player1.lock().unwrap();
        player1.set_empty_mana(1);
        player1.set_mana(1);

        player1.draw_cards(3, response);
        // NOTE: Draw cards requires the opposing player to be free.
        drop(player1);

        let mut player2 = self.player2.lock().unwrap();
        player2.draw_cards(4, response);
        drop(player2);

        // Create the coin.
        // TODO: Don't rely on epsilon.
        // TODO: Don't unwrap.
        let pack = self
            .packs
            .get_pack("steelburn", "epsilon")
            .unwrap()
            .lock()
            .unwrap();
        let the_coin = pack
            .cards
            .get_with_id("The Coin", Some(&self.player2))
            .unwrap();
        // TODO: Make doing this easier.
        let the_coin: &SharedCard = &the_coin.lock().unwrap().clone().into();

        let mut player2 = self.player2.lock().unwrap();
        player2.add_to_hand(the_coin);
        if let Some(response) = response {
            response.send_new_cards_packet(
                &mut player2,
                &CardCollection::from_vec(vec![the_coin.clone()]),
            );
        }

        let mut player1 = self.player1.lock().unwrap();
        // let mut player2 = self.player2.lock().unwrap();

        log!(
            Level::Debug,
            "Hand Sizes: ({}, {})",
            player1.hand.len(),
            player2.hand.len()
        );
        log!(
            Level::Debug,
            "Deck Sizes: ({}, {})",
            player1.deck.len(),
            player2.deck.len()
        );
    }

    pub fn end_turn(&mut self, response: &mut Option<&mut ResponsePacket>) {
        self.turn = self.turn.saturating_add(1);
        self.current_player_peer = if self.turn.is_multiple_of(2) {
            self.player1_peer
        } else {
            self.player2_peer
        };

        let current_player = self.get_current_player();
        let mut current_player_lock = current_player.lock().unwrap();

        current_player_lock.add_empty_mana(1);
        // TODO: Apply overload.
        let new_mana = current_player_lock.empty_mana;
        current_player_lock.set_mana(new_mana);
        current_player_lock.draw_cards(1, response);

        for card in &current_player_lock.board {
            card.lock().unwrap().set_exhausted(false);
        }

        // let binding = self.get_opposing_player();
        // let mut opposing_player = binding.lock().unwrap();
        // drop(current_player);
        // drop(opposing_player);
    }

    pub fn get_current_player(&self) -> SharedPlayer {
        if self.turn.is_multiple_of(2) {
            self.player1.clone()
        } else {
            self.player2.clone()
        }
    }

    pub fn get_opposing_player(&self) -> SharedPlayer {
        if self.turn.is_multiple_of(2) {
            self.player2.clone()
        } else {
            self.player1.clone()
        }
    }

    pub fn notify_death(&mut self, player: &mut Player) {
        let mut packet = ResponsePacket::new(
            "end_game".into(),
            None,
            player.is_starting_player,
            HashMap::from([(
                "reason".into(),
                format!("{} died", player.get_indexed_name()).into(),
            )]),
        );
        packet.send_to_sink(&player.sink).unwrap();
        packet
            .send_to_sink(&player.get_opponent().lock().unwrap().sink)
            .unwrap();

        self.running = false;
    }
}
