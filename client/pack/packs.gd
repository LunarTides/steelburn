extends Node


signal packs_loaded
signal packs_saved
signal pack_added(pack: Pack)
signal pack_removed(pack: Pack)


@export var packs: Array[Pack]
@export var loaded_packs: Array[Pack]


func _ready() -> void:
	load_packs()


func add_pack(pack: Pack):
	packs.append(pack)
	pack.load_companion()
	
	pack_added.emit(pack)
	save_packs()


func remove_pack(pack: Pack):
	packs.erase(pack)
	pack.unload_companion()
	
	pack_removed.emit(pack)
	save_packs()


func save_packs():
	var config := ConfigFile.new()
	config.set_value("packs", "packs", packs)
	config.save("user://packs.tres")
	
	packs_saved.emit()


func load_packs():
	var config := ConfigFile.new()
	config.load("user://packs.tres")
	var p = config.get_value("packs", "packs", [])
	if p:
		packs = p
		
		for pack in packs:
			pack.load_companion()
	
	packs_loaded.emit()
