class_name Pack
extends Resource

@export var name: String:
	set(value):
		name = value
		emit_changed()
@export var author: String:
	set(value):
		author = value
		emit_changed()
@export var description: String:
	set(value):
		description = value
		emit_changed()
@export var license: String:
	set(value):
		license = value
		emit_changed()
@export var version: String:
	set(value):
		version = value
		emit_changed()
@export var cards: Array[Card]:
	set(value):
		cards = value
		emit_changed()
@export var path: String:
	set(value):
		path = value
		emit_changed()


var companion: ClientCompanion


static func create_from_dict(dict: Dictionary) -> Pack:
	var pack := Pack.new()
	for key in dict.keys():
		var value = dict[key]
		
		if key == "cards":
			var c: Array[Card] = []
			for card_json in value:
				var card = Card.create_from_dict(card_json)
				c.append(card)
			pack.set(key, c)
			continue
		
		pack.set(key, value)
	return pack


static func create_from_path(path: String) -> Pack:
	if not path.ends_with("pack.toml"):
		push_error("Not a valid path to 'pack.toml': %s" % path)
		return null
	
	var contents = FileAccess.get_file_as_string(path)
	# TODO: Parse toml file.
	
	var pack = Pack.new()
	pack.path = path
	pack.name = "temp"
	pack.author = "temp"
	pack.description = "temp"
	pack.license = "temp"
	pack.version = "temp"
	return pack


func load_companion():
	if not path:
		return
	
	var client_path := path.get_base_dir().path_join("client").path_join("client.gd")
	if not FileAccess.file_exists(client_path):
		return
	
	var client_script: GDScript = load(client_path)
	# Add "extends ClientCompanion" to script if not there already.
	if client_script.get_instance_base_type() == &"RefCounted":
		client_script.source_code = "extends ClientCompanion\n\n%s" % client_script.source_code
		client_script.reload()
	
	companion = ClientCompanion.new()
	companion.set_script(client_script)
	companion.pack = self
	Socket.packed_recieved.connect(companion._on_packet_received)
	Packs.add_child(companion)


func unload_companion():
	if is_instance_valid(companion):
		companion.queue_free()
