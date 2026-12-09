class_name Player
extends Resource

signal hand_changed
signal board_changed

@export var username: String:
	set(value):
		username = value
		emit_changed()
@export var is_starting_player: bool:
	set(value):
		is_starting_player = value
		emit_changed()
# TODO: Don't assume this
@export var health: int = 30:
	set(value):
		health = value
		emit_changed()
@export var max_health: int = 30:
	set(value):
		max_health = value
		emit_changed()
@export var mana: int = 0:
	set(value):
		mana = value
		emit_changed()
@export var empty_mana: int = 0:
	set(value):
		empty_mana = value
		emit_changed()
@export var max_mana: int = 0:
	set(value):
		max_mana = value
		emit_changed()
@export var hand_size: int = 0:
	set(value):
		hand_size = value
		emit_changed()
@export var deck_size: int = 0:
	set(value):
		deck_size = value
		emit_changed()
@export var board_size: int = 0:
	set(value):
		board_size = value
		emit_changed()
@export var public_key: String:
	set(value):
		public_key = value
		emit_changed()

# NOTE: Elements are either Card or null.
var hand: Array[Variant]
var board: Array[Card]
var is_opponent: bool:
	get:
		return is_starting_player == Game.opponent.is_starting_player
var id: String:
	get:
		return "Player %s" % (1 if is_starting_player else 2)


func set_properties(packet: ResponsePacket):
	if packet.type != "player_info" and packet.type != "opponent_player_info":
		push_error("Invalid packet for populating player info. (%s)" % packet.type)
		return
	
	packet.set_properties(self)


func get_opponent() -> Player:
	return Game.player if Game.player.is_starting_player != is_starting_player else Game.opponent


func remove_from_location(card: Card):
	# NOTE: For some reaon, `find` doesn't work here.
	var hand_index = hand.filter(func(c: Card): return c and c.hash == card.hash)
	if hand_index.size() > 0:
		hand.erase(hand_index[0])
		hand_changed.emit()
		return
	
	var board_index = board.filter(func(c: Card): return c and c.hash == card.hash)
	if board_index.size() > 0:
		board.erase(board_index[0])
		board_changed.emit()
		return
