class_name GameNode
extends Node3D


@export var camera: Camera3D
@export var board: Area3D
@export var target: Target
@export var player_hand: Node3D
@export var opponent_hand: Node3D
@export var player_board: Node3D
@export var opponent_board: Node3D
@export var heroes: Node3D


# Called when the node enters the scene tree for the first time.
func _ready() -> void:
	Game.camera = camera
	Game.board = board
	Game.target = target
	Game.node = self


# Called every frame. 'delta' is the elapsed time since the previous frame.
func _process(delta: float) -> void:
	pass
