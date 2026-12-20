extends SceneTree

const Runtime = preload("res://addons/fledge_shaders/runtime.gd")
const Spirv = preload("res://addons/fledge_shaders/spirv.gd")
const SOURCE := "res://shader folder/scale.fdg"
var failed := false


func expect(condition: bool, message: String) -> void:
	if not condition:
		failed = true
		push_error(message)


func _initialize() -> void:
	_run.call_deferred()


func _run() -> void:
	var sample := load("res://scale.gd") as Script
	expect(sample != null and sample.get_instance_base_type() == &"Node", "Sample failed to load")
	var runtime := Runtime.new()
	var binary := FileAccess.get_file_as_bytes("res://scale.spv")
	expect(Spirv.has_compute(binary, "main", true), "Missing main")
	expect(runtime.prepare(PackedByteArray()).error != "", "Empty input accepted")
	var doubled := binary.duplicate()
	doubled.append_array(binary.slice(20))
	expect(runtime.prepare(doubled).error != "", "Multiple entries accepted")
	expect(runtime.device() == null, "Invalid input reached the GPU")

	var compiler := OS.get_environment("FLEDGE_BIN")
	OS.set_environment("FLEDGE_BIN", "fledge")
	expect(runtime.start_compile(SOURCE, "scale") != "", "Accepted relative compiler")
	OS.set_environment("FLEDGE_BIN", compiler)
	expect(runtime.start_compile(SOURCE, "../bad") != "", "Accepted invalid entry")
	expect(runtime.finish_compile().error != "", "No compiler was running")
	var generated := PackedByteArray()
	for entry in ["missing", "scale"]:
		var error := runtime.start_compile(SOURCE, entry)
		expect(error.is_empty(), error)
		if not error.is_empty():
			continue
		expect(runtime.start_compile(SOURCE, entry) != "", "Started two workers")
		while not runtime.compile_ready():
			await process_frame
		var result := runtime.finish_compile()
		if entry == "missing":
			expect(result.error != "", "Unknown entry compiled")
		else:
			expect(result.error == "", result.error)
			if result.error == "":
				generated = result.spirv
				expect(Spirv.has_compute(generated, "main", true), "Invalid background output")

	if "--gpu" in OS.get_cmdline_user_args() and not failed:
		_test_gpu(runtime, binary, generated)
	runtime.close()
	runtime.close()
	expect(runtime.device() == null, "Device still live")
	expect(runtime.prepare(binary).error != "", "Prepared a kernel on a closed instance")
	if not failed:
		print("Fledge runtime smoke passed")
	quit(1 if failed else 0)


func _test_gpu(runtime: Runtime, binary: PackedByteArray, generated: PackedByteArray) -> void:
	var copy := binary.duplicate()
	var first: Dictionary = runtime.prepare(copy)
	expect(first.error == "", first.error)
	if first.error != "":
		return
	expect(not first.cached, "Unexpected cache hit")
	copy[0] = 0
	expect(runtime.prepare(copy).error != "", "Cache followed a modified argument")
	var second: Dictionary = runtime.prepare(binary)
	expect(second.error == "" and second.cached, "Missed a byte-for-byte match")
	expect(first.shader == second.shader and first.pipeline == second.pipeline, "Different cached RIDs")
	for module in [binary, generated]:
		var data := PackedFloat32Array([1.0, 2.0, 3.0, 4.0])
		var result: Dictionary = runtime.dispatch_f32(module, data, Vector3i.ONE)
		expect(result.error == "", result.error)
		if result.error == "":
			expect(result.values == PackedFloat32Array([2.0, 4.0, 6.0, 8.0]), "Incorrect GPU output")
			print("GPU readback ", result.values)
	expect(runtime.release(binary.duplicate()), "Could not retire a cached kernel")
	expect(not runtime.release(binary), "Released the same kernel twice")
	var rebuilt := runtime.prepare(binary)
	expect(rebuilt.error == "" and not rebuilt.cached, "Retired pipeline still cached")
