extends PanelContainer

const PACK = preload("uid://c18mycevrn3ab")

@export var file_dialog: FileDialog
@export var packs_container: VBoxContainer


# Called when the node enters the scene tree for the first time.
func _ready() -> void:
	update_ui()
	Packs.packs_loaded.connect(update_ui)
	Packs.pack_added.connect(func(pack: Pack):
		update_ui()
	)
	Packs.pack_removed.connect(func(pack: Pack):
		update_ui()
	)


# Called every frame. 'delta' is the elapsed time since the previous frame.
func _process(delta: float) -> void:
	pass


func update_ui():
	for child in packs_container.get_children():
		child.queue_free()
	
	for pack in Packs.packs:
		var pack_ui = PACK.instantiate()
		pack_ui.pack = pack
		packs_container.add_child(pack_ui)


func _on_direct_import_button_pressed() -> void:
	file_dialog.popup_file_dialog()


func _on_file_dialog_file_selected(path: String) -> void:
	var pack = Pack.create_from_path(path)
	if not pack:
		return
	
	Packs.add_pack(pack)
