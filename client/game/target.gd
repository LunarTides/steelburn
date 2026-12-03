class_name Target
extends Node


signal card_selected(cardo: Cardo)
signal player_selected(player: Player)


var selecting: bool = false
var hovering_target: Node3D
var can_select_cards: bool
var can_select_players: bool
var path: Path3D
var has_set_path_follow_progress: bool = false
var from_location: Vector3
var path_follow_count: float = 8.0
var target_callback: Callable


# Called when the node enters the scene tree for the first time.
func _ready() -> void:
	Socket.packed_recieved.connect(_on_packet_received)


# Called every frame. 'delta' is the elapsed time since the previous frame.
func _process(delta: float) -> void:
	if is_instance_valid(path):
		if not path.curve.get_baked_length():
			path.hide()
			return
		
		path.show()
		
		var i: float = 0.0
		for path_follow: PathFollow3D in path.get_children():
			i += 1.0
			
			if not has_set_path_follow_progress:
				path_follow.progress_ratio = 1.0 / (path_follow_count / i)
				continue
			
			path_follow.progress_ratio += 1 * delta
		
		has_set_path_follow_progress = true


func _input(event: InputEvent) -> void:
	if selecting and event is InputEventMouseButton and event.button_index == MOUSE_BUTTON_RIGHT:
		selecting = false
		path.queue_free()


func all(from: Vector3, callback: Callable):
	selecting = true
	can_select_cards = true
	can_select_players = true
	target_callback = callback
	from_location = from
	create_path()


func card(from: Vector3, callback: Callable):
	selecting = true
	can_select_cards = true
	can_select_players = false
	target_callback = callback
	from_location = from
	create_path()


func player(from: Vector3, callback: Callable):
	selecting = true
	can_select_cards = false
	can_select_players = true
	target_callback = callback
	from_location = from
	create_path()


func create_path():
	if is_instance_valid(path):
		path.queue_free()
	
	has_set_path_follow_progress = false
	
	path = Path3D.new()
	path.curve = Curve3D.new()
	path.curve.add_point(from_location + Vector3(0, 0.25, 0))
	
	for i in range(path_follow_count):
		var path_follow = PathFollow3D.new()
		
		var mesh: MeshInstance3D = MeshInstance3D.new()
		var sphere := SphereMesh.new()
		sphere.radius = 0.2
		sphere.height = 0.1
		mesh.mesh = sphere
		
		var material: StandardMaterial3D = StandardMaterial3D.new()
		material.albedo_color = Color.WHITE if Game.our_turn else Color.YELLOW
		mesh.set_surface_override_material(0, material)
		path_follow.add_child(mesh)
		
		path.add_child(path_follow)
	
	add_child(path)


func set_card_hovering(cardo: Cardo, hovering: bool):
	if not selecting or not can_select_cards or cardo.global_position + Vector3(0, 0, -1) == from_location:
		return
	
	# TODO: Allow selecting cards in hand?
	if cardo.location != "Board":
		return
	
	has_set_path_follow_progress = false
	
	if path.curve.get_baked_length() > 0:
		path.curve.remove_point(1)
	
	if hovering:
		hovering_target = cardo
		
		path.curve.add_point(cardo.global_position + Vector3(0, 0.25, -1))
		path.curve.set_point_tilt(1, PI)
		
		set_intention(cardo.global_position + Vector3(0, 0.25, -1))
	elif hovering_target == cardo:
		hovering_target = null
		set_intention()


func set_card_clicked(cardo: Cardo):
	if not selecting or not can_select_cards:
		return
	
	if hovering_target == cardo:
		selecting = false
		path.queue_free()
		card_selected.emit(cardo)
		target_callback.call(cardo)
		set_intention()


func set_intention(to_location: Vector3 = Vector3.ZERO):
	if not Game.our_turn:
		return
	
	if to_location == Vector3.ZERO:
		var packet := Packet.from({
			"type": "clear_intentions",
			"data": {},
		})
		packet.send()
		return
	
	var from = from_location
	var to = to_location
	
	from -= Vector3(0, 0, 3.25)
	to += Vector3(0, 0, 3.25)
	
	var packet := Packet.from({
		"type": "set_intention",
		"data": {
			"type": "target",
			# NOTE: Switch em around to make it flow the other way.
			"from_location": JSON.from_native(from),
			"to_location": JSON.from_native(to),
		},
	})
	packet.send()


func _on_packet_received(packet: ResponsePacket):
	if Game.our_turn:
		return
	
	if packet.type == "clear_intentions":
		if not Game.our_turn and is_instance_valid(path):
			path.queue_free()
			return
	
	if packet.type != "set_intention" or packet.data.get("type") != "target":
		return
	
	var from = packet.data.get("from_location")
	var to = packet.data.get("to_location")
	
	if from:
		from_location = JSON.to_native(from)
		create_path()
	
	if to:
		path.curve.add_point(JSON.to_native(to))
		path.curve.set_point_tilt(1, PI)
