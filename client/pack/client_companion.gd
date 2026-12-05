class_name ClientCompanion
extends Node

@export var pack: Pack

## Returns a [Resource] from the filesystem located at [param path].
## Use this instead of [method @GDScript.load] when loading relative [Resource]s.
func import(path: String):
	var actual_path = pack.path.get_base_dir().path_join("client").path_join(path)
	return load(actual_path)


## Called when the game begins.
func _load():
	pass


func _on_packet_received(packet: ResponsePacket) -> void:
	pass
