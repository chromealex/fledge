extends Node

# Copy this script to the project and attach it to a Node.
const FledgeCompute = preload("res://addons/fledge_shaders/runtime.gd")
@export var compile_source := false
var runtime := FledgeCompute.new()


func _ready() -> void:
	set_process(false)
	if compile_source:
		var error := runtime.start_compile("res://shaders/scale.fdg", "scale")
		if not error.is_empty():
			push_error(error)
			return
		set_process(true)
	else:
		_run(FileAccess.get_file_as_bytes("res://shaders/scale.spv"))


func _process(_delta: float) -> void:
	if not runtime.compile_ready():
		return
	set_process(false)
	var result := runtime.finish_compile()
	if not result.error.is_empty():
		push_error(result.error)
		return
	_run(result.spirv)


func _run(binary: PackedByteArray) -> void:
	var input := PackedFloat32Array([1.0, 2.0, 3.0, 4.0])
	var expected := PackedFloat32Array([2.0, 4.0, 6.0, 8.0])
	for run in range(2):
		var result := runtime.dispatch_f32(binary, input, Vector3i.ONE)
		if not result.error.is_empty():
			push_error(result.error)
			return
		if result.values != expected or result.cached != (run == 1):
			push_error("Unexpected readback or cache state.")
			return
		print("Fledge scale ", result.values, " cached=", result.cached)


func _exit_tree() -> void:
	runtime.close()
