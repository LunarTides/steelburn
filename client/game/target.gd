class_name Target
extends Node


signal card_selected(cardo: Cardo)
signal player_selected(player: Player)
signal cancelled


var selecting: bool = false
var hovering_target: Node3D
var can_select_cards: bool
var can_select_players: bool
var path: Path3D
var has_set_path_follow_progress: bool = false
var from: Node3D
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
		cancelled.emit()


func all(from_node: Node3D, callback: Callable):
	selecting = true
	can_select_cards = true
	can_select_players = true
	target_callback = callback
	from = from_node
	create_path()


func card(from_node: Node3D, callback: Callable):
	selecting = true
	can_select_cards = true
	can_select_players = false
	target_callback = callback
	from = from_node
	create_path()


func player(from_node: Node3D, callback: Callable):
	selecting = true
	can_select_cards = false
	can_select_players = true
	target_callback = callback
	from = from_node
	create_path()


func create_path():
	if is_instance_valid(path):
		path.queue_free()
	
	has_set_path_follow_progress = false
	
	path = Path3D.new()
	path.curve = Curve3D.new()
	path.curve.add_point(from.global_position + Vector3(0, 0.25, -0.75))
	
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
	if not selecting or not can_select_cards or cardo == from:
		return
	
	# TODO: Allow selecting cards in hand?
	if cardo.location != "Board" and cardo.location != "Hero":
		return
	
	has_set_path_follow_progress = false
	
	if not path:
		create_path()
	
	if path.curve.get_baked_length() > 0:
		path.curve.remove_point(1)
	
	if hovering:
		hovering_target = cardo
		
		path.curve.add_point(cardo.global_position + Vector3(0, 0.25, -1))
		path.curve.set_point_tilt(1, PI)
		
		set_intention(from, cardo)
	elif hovering_target == cardo:
		hovering_target = null
		clear_intentions()


func set_card_clicked(cardo: Cardo):
	if not selecting or not can_select_cards or cardo == from:
		return
	
	if hovering_target == cardo:
		selecting = false
		path.queue_free()
		clear_intentions()
		
		if cardo.card.location == "Hero":
			player_selected.emit(cardo.player)
			target_callback.call(cardo.player)
			return
		
		card_selected.emit(cardo)
		target_callback.call(cardo)


func set_intention(from: Node3D, to: Node3D):
	if not Game.our_turn:
		return
	
	var from_string = from.card.hash if from is Cardo else from.id
	if from.card.location == "Hand":
		from_string = "hand_%s" % from.player.hand.find(from.card)
	
	var to_string = to.card.hash if to is Cardo else to.id
	
	var packet := Packet.from({
		"type": "set_intention",
		"data": {
			"type": "target",
			"from": from_string,
			"to": to_string,
		},
	})
	packet.send()


func get_intention_position_of_target(target: Node3D):
	var position := target.global_position
	
	if target is Cardo:
		position += Vector3(0, 0.25, -1)
	
	return position


func clear_intentions():
	var packet := Packet.from({
		"type": "clear_intentions",
		"data": {},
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
	
	var from_string: String = packet.data.get("from")
	var to_string: String = packet.data.get("to")
	
	if from_string:
		if from_string.begins_with("hand_"):
			var index = from_string.split("hand_")[1].to_int()
			from = Game.node.opponent_hand.get_child(index)
		else:
			var card := Card.find_from_hash(from_string)
			from = card.get_cardo()
		create_path()
	
	if to_string:
		var cardo: Node3D
		if to_string.begins_with("hand_"):
			var index = to_string.split("hand_")[1].to_int()
			cardo = Game.node.opponent_hand.get_child(index)
		else:
			var card := Card.find_from_hash(to_string)
			cardo = card.get_cardo()
		path.curve.add_point(get_intention_position_of_target(cardo))
		path.curve.set_point_tilt(1, PI)
