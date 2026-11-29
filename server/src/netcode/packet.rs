use std::{
    collections::{HashMap, hash_map::Entry},
    ops::Deref,
};

use log::{Level, log};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio_tungstenite::tungstenite::Message;

use crate::{
    card::{Location, SharedCard},
    card_collection::CardCollection,
    netcode::net::Tx,
    player::{Player, SharedPlayer},
};

#[derive(Serialize, Deserialize, Debug)]
pub struct Packet {
    #[serde(rename = "type")]
    pub packet_type: String,
    pub id: String,
    pub data: HashMap<String, Value>,
}
impl Packet {
    pub const fn new(packet_type: String, id: String, data: HashMap<String, Value>) -> Self {
        Self {
            packet_type,
            id,
            data,
        }
    }
}
impl From<Packet> for Message {
    fn from(val: Packet) -> Self {
        Self::Text(serde_json::to_string(&val).unwrap().into())
    }
}
impl From<&Packet> for Message {
    fn from(val: &Packet) -> Self {
        Self::Text(serde_json::to_string(&val).unwrap().into())
    }
}
impl From<ResponsePacket> for Packet {
    fn from(value: ResponsePacket) -> Self {
        Self {
            data: value.request_data,
            id: value.id.unwrap_or_default(),
            packet_type: value.packet_type,
        }
    }
}

type ResponseChanges = HashMap<String, HashMap<String, Value>>;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ResponsePacket {
    #[serde(rename = "type")]
    pub packet_type: String,
    pub id: Option<String>,
    pub is_starting_player: bool,
    #[serde(skip)]
    pub request_data: HashMap<String, Value>,
    #[serde(rename = "data")]
    pub response_data: HashMap<String, Value>,
    #[serde(skip)]
    pub response_cards: HashMap<String, CardCollection>,
    pub error: Option<String>,
    #[serde(skip)]
    pub changes: (ResponseChanges, ResponseChanges),
    #[serde(rename = "changes")]
    pub personalized_chages: ResponseChanges,
}
impl ResponsePacket {
    pub fn new(
        packet_type: String,
        id: Option<String>,
        is_starting_player: bool,
        response_data: HashMap<String, Value>,
    ) -> Self {
        Self {
            packet_type,
            id,
            is_starting_player,
            request_data: HashMap::new(),
            response_data,
            response_cards: HashMap::new(),
            error: None,
            changes: (HashMap::new(), HashMap::new()),
            personalized_chages: HashMap::new(),
        }
    }

    pub fn add_card(&mut self, key: &str, card: SharedCard) {
        if let Entry::Vacant(c) = self.response_cards.entry(key.to_string()) {
            c.insert(CardCollection::from_vec(vec![card]));
            return;
        }

        let cards = self.response_cards.get_mut(key).unwrap();
        cards.push(card);
    }

    pub fn add_cards(&mut self, key: &str, cards: CardCollection) {
        self.response_cards.insert(key.to_string(), cards);
    }

    pub const fn get_player_changes(&mut self, player: &Player) -> &mut ResponseChanges {
        // TODO: Make this more nuanced.
        if player.is_starting_player {
            &mut self.changes.0
        } else {
            &mut self.changes.1
        }
    }

    pub const fn get_opponent_changes(&mut self, player: &Player) -> &mut ResponseChanges {
        // TODO: Make this more nuanced.
        if player.is_starting_player {
            &mut self.changes.1
        } else {
            &mut self.changes.0
        }
    }

    fn use_player_changes(&mut self, player: &mut Player) {
        if player.hand.is_dirty() {
            player
                .changes
                .insert("hand_size".into(), player.hand.len().into());
            player.hand.clear_dirty();
        }
        if player.deck.is_dirty() {
            player
                .changes
                .insert("deck_size".into(), player.deck.len().into());
            player.deck.clear_dirty();
        }
        if player.board.is_dirty() {
            player
                .changes
                .insert("board_size".into(), player.board.len().into());
            player.board.clear_dirty();
        }

        // Use card changes from player.
        for card in &player.deck {
            self.use_card_changes_shared(player, &card);
        }
        for card in &player.hand {
            self.use_card_changes_shared(player, &card);
        }
        for card in &player.board {
            self.use_card_changes_shared(player, &card);
        }
        for card in &player.oblivion {
            if card.lock().unwrap().location != Location::Oblivion {
                // The card is no longer in oblivion.
                continue;
            }

            self.use_card_changes_shared(player, &card);
        }

        player.oblivion.clear();

        if player.changes.is_empty() {
            return;
        }

        let name = player.get_indexed_name();

        // Log the changes for both players.
        for changes in [&mut self.changes.0, &mut self.changes.1] {
            if !changes.contains_key(&name) {
                changes.insert(name.clone(), HashMap::new());
            }

            let chgs = changes.get_mut(&name).unwrap();
            for (k, v) in player.changes.clone() {
                chgs.insert(k, v);
            }
        }

        player.changes.clear();
    }

    fn use_card_changes_shared(&mut self, player: &Player, card: &SharedCard) {
        let mut card_lock = card.lock().unwrap();
        if card_lock.changes.is_empty() {
            return;
        }

        if (!card_lock.has_sent_to_player1 && player.is_starting_player)
            || (!card_lock.has_sent_to_player2 && !player.is_starting_player)
        {
            // The player hasn't recieved any information about this card before. It is unknown, so don't send any changes.
            return;
        }

        let changes = self.get_player_changes(player);
        let hash = card_lock.hash.to_string();
        if !changes.contains_key(&hash) {
            changes.insert(hash.clone(), HashMap::new());
        }

        let new_changes = card_lock.changes.clone();

        let chgs = changes.get_mut(&hash).unwrap();
        chgs.extend(new_changes.clone());
        card_lock.changes.clear();

        // TODO: When we add a graveyard, this should be added here.
        if card_lock.location == Location::Board || card_lock.location == Location::Oblivion {
            if (!card_lock.has_sent_to_player1 && !player.is_starting_player)
                || (!card_lock.has_sent_to_player2 && player.is_starting_player)
            {
                // The opponent hasn't recieved any information about this card before. It is unknown, so don't send any changes.
                return;
            }

            // The card is on the board. Also send the changes to the opponent.
            // If the card has been oblivionated, changes should also be sent to the opponent.
            let opponent_changes = self.get_opponent_changes(player);
            if !opponent_changes.contains_key(&hash) {
                opponent_changes.insert(hash.clone(), HashMap::new());
            }

            let chgs = opponent_changes.get_mut(&hash).unwrap();
            chgs.extend(new_changes);
        }
    }

    pub fn prepare_for_send(&mut self, player: &mut Player, opponent: &mut Player) {
        let is_player_1 = player.is_starting_player;

        self.use_player_changes(player);
        self.use_player_changes(opponent);

        for (key, cards) in &self.response_cards {
            let mut json_cards = Vec::new();

            for card in cards {
                let mut card_lock = card.lock().unwrap();

                if (card_lock.has_sent_to_player1 && is_player_1)
                    || (card_lock.has_sent_to_player2 && !is_player_1)
                {
                    // The card has already been sent before. Only send the hash.
                    json_cards.push(card_lock.hash.to_string().into());
                } else {
                    // The card hasn't been sent to this player before. Send the entire card.
                    let mut clone = card_lock.clone();
                    clone.hash = card_lock.hash;
                    json_cards.push(serde_json::to_value(clone).unwrap());
                }

                log!(
                    Level::Debug,
                    "Card for {}: {} {}",
                    player.is_starting_player,
                    card_lock.has_sent_to_player1,
                    card_lock.has_sent_to_player2
                );

                card_lock.has_sent_to_player1 = card_lock.has_sent_to_player1 || is_player_1;
                card_lock.has_sent_to_player2 = card_lock.has_sent_to_player2 || !is_player_1;
            }

            if json_cards.len() > 1 {
                // There's more than one card. Insert it as an array.
                self.response_data.insert(key.clone(), json_cards.into());
            } else if !json_cards.is_empty() {
                // There's only one card. Insert it as a single element, rather than an array.
                self.response_data
                    .insert(key.clone(), json_cards.first().unwrap().clone());
            }
        }

        self.censor(player);
    }

    fn censor(&mut self, player: &Player) {
        // TODO: Implement.
    }

    /// Sends the packet to a player.
    /// This changes the packet according to what the player should know.
    pub fn send_to(
        &mut self,
        player: &mut Player,
    ) -> Result<(), futures_channel::mpsc::TrySendError<Message>> {
        self.prepare_for_send(player, &mut player.get_opponent().lock().unwrap());

        let changes = self.get_player_changes(player).clone();
        self.personalized_chages.clone_from(&changes);

        // FIXME: This is not a good idea, but we need something like this anyway. Ughhhh
        // let changes = self.get_opponent_changes(player).clone();
        // self.personalized_chages.extend(changes);

        player.sink.unbounded_send(self.deref().into())?;
        self.personalized_chages.clear();
        Ok(())
    }

    pub fn send_to_with_opponent(
        &mut self,
        player: &mut Player,
        opponent: &mut Player,
    ) -> Result<(), futures_channel::mpsc::TrySendError<Message>> {
        self.prepare_for_send(player, opponent);

        let changes = self.get_player_changes(player).clone();
        self.personalized_chages.clone_from(&changes);

        player.sink.unbounded_send(self.deref().into())?;
        self.personalized_chages.clear();
        Ok(())
    }

    /// Sends the packet directly to a sink. This doesn't modify the packet, so be careful.
    pub fn send_to_sink(
        &mut self,
        sink: &Tx,
    ) -> Result<(), futures_channel::mpsc::TrySendError<Message>> {
        sink.unbounded_send(self.deref().into())?;
        self.personalized_chages.clear();
        Ok(())
    }

    /// Sends the packet to a player.
    /// This changes the packet according to what the player should know.
    ///
    /// Calls `send_to` if the player is a Some value, otherwise calls `send_to_no_changes`.
    pub fn send_to_option(
        &mut self,
        sink: &Tx,
        player: Option<&mut Player>,
    ) -> Result<(), futures_channel::mpsc::TrySendError<Message>> {
        if let Some(player) = player {
            self.send_to(player)
        } else {
            self.send_to_sink(sink)
        }
    }

    /// Sends the packet to a player.
    /// This changes the packet according to what the player should know.
    ///
    /// Calls `send_to` if the player is a Some value, otherwise calls `send_to_no_changes`.
    pub fn send_to_option_shared(
        &mut self,
        sink: &Tx,
        player: Option<SharedPlayer>,
    ) -> Result<(), futures_channel::mpsc::TrySendError<Message>> {
        if let Some(player) = player {
            self.send_to(&mut player.lock().unwrap())
        } else {
            self.send_to_sink(sink)
        }
    }

    pub fn send_new_cards_packet(&mut self, player: &mut Player, cards: &CardCollection) {
        // Send cards to clients.
        self.is_starting_player = player.is_starting_player;
        // TODO: Is this smart? Does this properly send correct information for both peers?
        self.prepare_for_send(player, &mut player.get_opponent().lock().unwrap());

        // Friendly
        let mut friendly_response = self.clone();
        friendly_response.packet_type = "new_cards".into();
        friendly_response.add_cards("cards", cards.clone());
        friendly_response.send_to(player).unwrap();

        // Opponent
        let mut opponent_response = self.clone();
        opponent_response.packet_type = "new_cards".into();
        opponent_response
            .response_data
            .insert("amount".into(), cards.len().into());
        opponent_response
            .send_to_with_opponent(&mut player.get_opponent().lock().unwrap(), player)
            .unwrap();
    }
}
impl From<ResponsePacket> for Message {
    fn from(val: ResponsePacket) -> Self {
        Self::Text(serde_json::to_string(&val).unwrap().into())
    }
}
impl From<&ResponsePacket> for Message {
    fn from(val: &ResponsePacket) -> Self {
        Self::Text(serde_json::to_string(&val).unwrap().into())
    }
}
impl From<Packet> for ResponsePacket {
    fn from(value: Packet) -> Self {
        let mut response = Self::new(value.packet_type, Some(value.id), true, HashMap::default());
        response.request_data = value.data;
        response
    }
}
