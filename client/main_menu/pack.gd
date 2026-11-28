extends MarginContainer


@export var pack: Pack:
	set(value):
		pack = value
		update_ui()
@export var name_label: Label
@export var author_label: Label
@export var cards_label: Label


# Called when the node enters the scene tree for the first time.
func _ready() -> void:
	update_ui()


# Called every frame. 'delta' is the elapsed time since the previous frame.
func _process(delta: float) -> void:
	pass


func update_ui():
	if not pack:
		return
	
	name_label.text = "%s (%s)" % [pack.name, pack.version]
	author_label.text = "by @%s" % pack.author
	cards_label.text = "%s Cards" % pack.cards.size()


func _on_delete_button_pressed() -> void:
	Packs.remove_pack(pack)
	#queue_free()
