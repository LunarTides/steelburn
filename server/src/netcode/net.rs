use std::{
    collections::HashMap,
    error::Error,
    net::SocketAddr,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use futures_channel::mpsc::{UnboundedSender, unbounded};
use futures_util::{StreamExt, TryStreamExt, future, pin_mut};
use log::{Level, log};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use ulid::Ulid;

use crate::{
    Cli, Shared,
    netcode::{
        games::Games,
        packet::{Packet, ResponsePacket},
        packet_handler::handle_packet,
        peer_map::PeerMap,
        queue::Queue,
    },
    pack::PackCollection,
    player::Player,
};

pub type Tx = UnboundedSender<Message>;
pub type SharedPlayerInfo = Shared<PlayerInfo>;
pub type Poisoned<'a, T> = PoisonError<MutexGuard<'a, T>>;

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct PlayerInfo {
    pub username: String,
    pub public_key: String,
    // Don't send the deckcode to the clients.
    #[serde(skip_serializing)]
    pub deckcode: String,
}

#[allow(
    clippy::significant_drop_tightening,
    reason = "We can't drop `peers` earlier than this."
)]
fn try_matchmake(packs: &PackCollection, peer_map: &PeerMap, queue: &Queue, games: &Games) {
    let Some((peer1, peer2)) = queue.try_matchmake() else {
        return;
    };

    // Two peers have been matchmade.
    log!(Level::Info, "Starting game for peers {peer1} and {peer2}");

    // TODO: Is unwrap safe here?
    let peers_lock = peer_map.get().unwrap();
    let (info1, sink1) = &peers_lock.get(&peer1).unwrap();
    let (info2, sink2) = &peers_lock.get(&peer2).unwrap();

    let game = games.add(
        packs,
        peer_map,
        peer1,
        sink1.clone(),
        info1.clone(),
        peer2,
        sink2.clone(),
        info2.clone(),
    );
    log!(Level::Debug, "Games: {games:?}");

    // Set decks.
    if let Err(err) = Player::setup_deck_from_deckcode(&game, true) {
        // TODO: We should probably handle this somehow.
        log!(Level::Error, "{err}");
    }
    if let Err(err) = Player::setup_deck_from_deckcode(&game, false) {
        // TODO: We should probably handle this somehow.
        log!(Level::Error, "{err}");
    }

    let mut game_lock = game.lock().unwrap();
    log!(
        Level::Debug,
        "Deck 1: {:?}",
        game_lock.player1.lock().unwrap().deck
    );
    log!(
        Level::Debug,
        "Deck 2: {:?}",
        game_lock.player2.lock().unwrap().deck
    );

    log!(Level::Debug, "Sending opponent info");
    for i in 0..2 {
        let (peer, info, sink, player) = if i == 0 {
            // Send player 2 info to sink 1.
            (peer1, info2, sink1, game_lock.get_player_from_peer(peer1))
        } else {
            // Send player 1 info to sink 2.
            (peer2, info1, sink2, game_lock.get_player_from_peer(peer2))
        };

        // Send player info.
        let mut response =
            ResponsePacket::new("opponent_player_info".into(), None, false, HashMap::new());

        // TODO: Is unwrap safe here?
        let map = serde_json::to_value(info.lock().unwrap().clone()).unwrap();
        let map = map.as_object().unwrap().clone();
        for (k, v) in map {
            response.response_data.insert(k, v);
        }

        // FIXME: Unwrap here will probably poison the peer map.
        response
            .send_to_option_shared(sink, player.clone())
            .unwrap();

        // Send `begin_game` packet.
        log!(Level::Debug, "Sending 'begin_game' packet");
        let mut response = ResponsePacket::new(
            "begin_game".into(),
            None,
            game_lock.is_peer_starting_player(peer),
            HashMap::new(),
        );
        // FIXME: This will probably poison the peer map.
        response.send_to_option_shared(sink, player).unwrap();
    }

    drop(peers_lock);
    log!(Level::Debug, "Starting game");
    let mut response = ResponsePacket::new("begin_game".into(), None, false, HashMap::new());
    game_lock.start_game(&mut Some(&mut response));
}

fn handle_client_packet(
    cli: &Cli,
    packs: &PackCollection,
    peer_map: &PeerMap,
    queue: &Queue,
    games: &Games,
    peer: SocketAddr,
    packet: Packet,
) {
    log!(Level::Debug, "Handling packet {packet:?} from {peer}");

    // TODO: Is unwrap safe here?
    let peer_info = peer_map.get_entry(&peer).unwrap();

    let mut response: ResponsePacket = packet.into();

    if response.packet_type == "player_info" {
        let mut info_lock = peer_info.0.lock().unwrap();

        if let Some(username) = response.request_data.get("username") {
            info_lock.username = username.as_str().unwrap().into();
            log!(Level::Debug, "Renamed {peer} to: {}", info_lock.username);
        }
        if let Some(public_key) = response.request_data.get("public_key") {
            info_lock.public_key = public_key.as_str().unwrap().into();
            log!(
                Level::Debug,
                "Set pub key of {peer} to: {}",
                info_lock.public_key
            );
        }
        if let Some(deckcode) = response.request_data.get("deckcode") {
            info_lock.deckcode = deckcode.as_str().unwrap().into();
            log!(
                Level::Debug,
                "Set {peer}'s deckcode to: {}",
                info_lock.deckcode
            );
        }

        // Respond.
        // NOTE: Include the automatically generated username if the packet didn't include one.
        response
            .response_data
            .insert("username".into(), info_lock.username.clone().into());
        response.send_to_sink(&peer_info.1).unwrap();
        return;
    } else if response.packet_type == "enter_queue" {
        // TODO: Block player from entering queue if they haven't sent their player info.
        queue.add(peer);

        // Respond.
        response.send_to_sink(&peer_info.1).unwrap();

        drop(peer_info);
        log!(Level::Debug, "Queue: {queue:?}");
        try_matchmake(packs, peer_map, queue, games);
        return;
    }

    drop(peer_info);
    if games.peer_in_game(peer) {
        handle_packet(cli, peer_map, games, peer, response);
    }

    if let Some(game) = games.get_game_from_peer(peer) {
        if !game.lock().unwrap().running {
            // Game has stopped running.
            games.remove_by_peer(peer);
        }
    }
}

fn handle_disconnect(peer_map: &PeerMap, queue: &Queue, games: &Games, addr: SocketAddr) {
    let response = ResponsePacket::new(
        "end_game".into(),
        None,
        false,
        HashMap::from([("reason".into(), "opponent_disconnected".into())]),
    );
    games.send_message_by_peer(peer_map, addr, response.into());

    if let Some(opposing_peer) = games.get_opposing_peer(addr) {
        log!(
            Level::Info,
            "Game between {addr} and {opposing_peer} ended since {addr} disconnected."
        );

        // Automatically add opposing peer back to queue.
        // queue.add(opposing_peer);
        // try_matchmake(&peer_map, &queue, &games);
    }

    log!(Level::Debug, "{addr} disconnected");
    // TODO: Is unwrap safe here?
    peer_map.remove(&addr).unwrap();
    queue.remove(addr);
    games.remove_by_peer(addr);
    log!(Level::Debug, "Games: {games:?}");
}

async fn handle_connection(
    cli: Cli,
    packs: PackCollection,
    peer_map: PeerMap,
    queue: Queue,
    games: Games,
    raw_stream: TcpStream,
    addr: SocketAddr,
) {
    log!(Level::Debug, "Incoming TCP connection from: {addr}");

    let ws_stream = match tokio_tungstenite::accept_async(raw_stream).await {
        Ok(ws_stream) => ws_stream,
        Err(err) => {
            log!(Level::Error, "Could not accept connection. {err}");
            return;
        }
    };

    log!(Level::Debug, "WebSocket connection established: {addr}");
    let (tx, rx) = unbounded();

    // Send packet to peer.
    let packet = Packet::new(
        "server_info".into(),
        String::new(),
        HashMap::from([
            ("queue_size".into(), json!(queue.len())),
            ("cheats".into(), json!(&cli.cheats)),
        ]),
    );
    tx.unbounded_send(packet.into()).unwrap();

    // Insert the write part of this peer to the peer map.
    let player_info = PlayerInfo {
        username: format!("Anon {}", Ulid::generate()),
        ..Default::default()
    };
    // TODO: Is unwrap safe here?
    peer_map
        .insert(addr, (Arc::new(Mutex::new(player_info)), tx))
        .unwrap();

    let (outgoing, incoming) = ws_stream.split();

    let broadcast_incoming = incoming.try_for_each(|msg| {
        if msg.is_close() {
            return future::ok(());
        }

        // Peer sent a message.
        let message = match msg.to_text() {
            Ok(message) => message,
            Err(err) => {
                log!(Level::Error, "Peer {addr} sent invalid message.");
                return future::err(err);
            }
        };

        let packet: Packet = match serde_json::from_str(message) {
            Ok(value) => value,
            Err(err) => {
                log!(Level::Error, "Error when parsing message from {addr}");
                return future::err(tokio_tungstenite::tungstenite::Error::Utf8(format!(
                    "error when parsing message from {addr}. {err}"
                )));
            }
        };

        log!(Level::Debug, "Received a packet from {addr}: {packet:?}");
        handle_client_packet(&cli, &packs, &peer_map, &queue, &games, addr, packet);

        // let peers = peer_map.lock().unwrap();

        // Repeat message to all clients except for sender.
        // let broadcast_recipients = peers
        //     .iter()
        //     .filter(|(peer_addr, _)| peer_addr != &&addr)
        //     .map(|(_, ws_sink)| ws_sink);

        // for recp in broadcast_recipients {
        //     recp.unbounded_send(msg.clone()).unwrap();
        // }

        future::ok(())
    });

    let recieve_from_others = rx.map(Ok).forward(outgoing);

    pin_mut!(broadcast_incoming, recieve_from_others);
    future::select(broadcast_incoming, recieve_from_others).await;

    // Peer disconnected
    handle_disconnect(&peer_map, &queue, &games, addr);
}

#[tokio::main]
pub async fn listen(cli: &Cli, packs: &PackCollection) -> Result<(), Box<dyn Error>> {
    let port = cli.port.unwrap_or(56040);

    // TODO: Add reconnecting.
    // TODO: Add proper handling for CTRL+C.
    let addr = format!("127.0.0.1:{port}");
    // TODO: Make sure these global mutexes are never poisoned.
    let peer_map = PeerMap::default();
    let queue = Queue::default();
    let games = Games::default();

    let listener = TcpListener::bind(&addr).await?;
    log!(Level::Info, "Listening on {addr}");

    while let Ok((stream, addr)) = listener.accept().await {
        assert!(!peer_map.is_poisoned(), "Peer map is poisoned.");
        assert!(!queue.is_poisoned(), "Queue is poisoned.");
        assert!(!games.is_poisoned(), "Games is poisoned.");

        // TODO: Handle panics. Delete game / peer from queue. Automatically spawn new task to handle connection and send 'server_panicked' packet.
        tokio::spawn(handle_connection(
            cli.clone(),
            packs.clone(),
            peer_map.clone(),
            queue.clone(),
            games.clone(),
            stream,
            addr,
        ));
    }

    Ok(())
}
