extends SceneTree

const Builder = preload("res://addons/fledge_shaders/builder.gd")
const SOURCE := "res://shader folder/scale.fdg"
const OUTPUT := "res://shader folder/scale.scale.glsl"

var failed := false


func expect(condition: bool, message: String) -> void:
	if not condition:
		failed = true
		push_error(message)


func _initialize() -> void:
	var plugin := load("res://addons/fledge_shaders/plugin.gd") as Script
	expect(plugin != null and plugin.get_instance_base_type() == &"EditorPlugin", "Editor script did not load")
	expect(not Builder.has_compute(PackedByteArray(), "scale"), "Accepted empty SPIR-V")
	var binary := FileAccess.get_file_as_bytes("res://example.spv")
	expect(Builder.has_compute(binary, "scale"), "Missing scale")
	expect(not Builder.has_compute(binary, "other"), "Wrong entry accepted")
	binary.encode_u32(20, 0)
	expect(not Builder.has_compute(binary, "scale"), "Accepted a zero-length instruction")
	expect(Builder.build(SOURCE, "../bad") != "", "Unsafe name accepted")
	expect(Builder.build(SOURCE, "missing") != "", "Missing entry accepted")
	expect(not FileAccess.file_exists(OUTPUT), "Failure created an output")

	var result := Builder.build(SOURCE, "scale")
	expect(result == "", result)
	var good := FileAccess.get_file_as_string(OUTPUT)
	expect(good.begins_with(Builder.MARK) and good.contains("local_size_x = 4"), "Invalid output")
	expect(Builder.build(SOURCE, "scale") == "", "Could not update generated output")
	for tool in ["FLEDGE_BIN", "SPIRV_CROSS_BIN", "GLSLANG_VALIDATOR_BIN"]:
		var original := OS.get_environment(tool)
		OS.set_environment(tool, ProjectSettings.globalize_path("res://missing tool"))
		expect(Builder.build(SOURCE, "scale") != "", "Ignored a missing tool")
		expect(FileAccess.get_file_as_string(OUTPUT) == good, "A failure changed the shader")
		OS.set_environment(tool, original)
	var stream := FileAccess.open(OUTPUT, FileAccess.WRITE)
	stream.store_string("// written by hand")
	stream.close()
	expect(Builder.build(SOURCE, "scale") != "", "Accepted an unrelated output")
	expect(FileAccess.get_file_as_string(OUTPUT) == "// written by hand", "Lost the previous file")
	if not failed:
		print("Fledge Godot smoke passed")
	quit(1 if failed else 0)
