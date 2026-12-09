extends Node3D


@export var player1: Cardo
@export var player2: Cardo


# Called when the node enters the scene tree for the first time.
func _ready() -> void:
	# TODO: Don't assume this.
	player1.card.health = 30
	player2.card.health = 30
	
	player1.card.hash = "Player 1" if Game.player.is_starting_player else "Player 2"
	player2.card.hash = "Player 2" if Game.player.is_starting_player else "Player 1"
	
	player1.player = Game.starting_player
	player2.player = Game.starting_player.get_opponent()
	
	Game.player.changed.connect(_on_player_changed.bind(Game.player, player1))
	Game.opponent.changed.connect(_on_player_changed.bind(Game.opponent, player2))


# Called every frame. 'delta' is the elapsed time since the previous frame.
func _process(delta: float) -> void:
	pass


func _on_player_changed(player: Player, cardo: Cardo):
	cardo.card.health = player.health
