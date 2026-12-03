extends Node3D


@export var camera: Camera3D
@export var board: Area3D
@export var target: Target


# Called when the node enters the scene tree for the first time.
func _ready() -> void:
	Game.camera = camera
	Game.board = board
	Game.target = target


# Called every frame. 'delta' is the elapsed time since the previous frame.
func _process(delta: float) -> void:
	pass
