extends ClientCompanion

func _ready():
	print("companion ready")


func _load():
	print("companion loaded")


func _on_packet_received(packet: ResponsePacket):
	if packet.type == "gamma_high_score_start":
		var text = packet.data.text
		print(text)

		var CONTROL: PackedScene = import("./control.tscn")
		var control = CONTROL.instantiate()
		add_child(control)
