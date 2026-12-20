extends RefCounted

## In-game compute on a local device. Only bytecode generation runs on a worker.
## Call all public methods from one thread. Close the instance before unloading it.
const Spirv = preload("spirv.gd")

var _worker: Thread
var _device: RenderingDevice
var _kernels: Array[Dictionary] = []
var _closed := false


## Return borrowed RIDs for this instance's local device. Keep a private copy
## of the exact key. Editing the input array must never mutate a cache entry.
func prepare(binary: PackedByteArray) -> Dictionary:
	if _closed:
		return {"error": "Compute runtime is closed."}
	for kernel in _kernels:
		if kernel.binary == binary:
			return {"error": "", "cached": true, "shader": kernel.shader, "pipeline": kernel.pipeline}
	if not Spirv.has_compute(binary, "main", true):
		return {"error": "Expected one SPIR-V compute entry named main. Use --entry-main."}
	if _device == null:
		_device = RenderingServer.create_local_rendering_device()
	if _device == null:
		return {"error": "A local RenderingDevice is required. Use Forward+ or Mobile."}
	var module := RDShaderSPIRV.new()
	module.set_stage_bytecode(RenderingDevice.SHADER_STAGE_COMPUTE, binary)
	var shader := _device.shader_create_from_spirv(module)
	if not shader.is_valid():
		return {"error": "RenderingDevice rejected the SPIR-V module."}
	var pipeline := _device.compute_pipeline_create(shader)
	if not pipeline.is_valid() or not _device.compute_pipeline_is_valid(pipeline):
		if pipeline.is_valid():
			_device.free_rid(pipeline)
		_device.free_rid(shader)
		return {"error": "Could not create the compute pipeline."}
	_kernels.append({"binary": binary.duplicate(), "shader": shader, "pipeline": pipeline})
	return {"error": "", "cached": false, "shader": shader, "pipeline": pipeline}


## Borrow the same device as the RIDs returned by prepare() for custom bindings.
func device() -> RenderingDevice:
	return _device


## One read/write float32 storage buffer at set 0, binding 0. The shader must
## check its own bounds. The caller chooses the number of workgroups.
func dispatch_f32(binary: PackedByteArray, values: PackedFloat32Array, groups: Vector3i = Vector3i.ONE) -> Dictionary:
	if values.is_empty() or groups.x <= 0 or groups.y <= 0 or groups.z <= 0:
		return {"error": "Provide a nonempty buffer and positive workgroup counts."}
	var kernel := prepare(binary)
	if not kernel.error.is_empty():
		return kernel
	var bytes := values.to_byte_array()
	var buffer := _device.storage_buffer_create(bytes.size(), bytes)
	if not buffer.is_valid():
		return {"error": "Could not allocate the storage buffer."}
	var uniform := RDUniform.new()
	uniform.uniform_type = RenderingDevice.UNIFORM_TYPE_STORAGE_BUFFER
	uniform.binding = 0
	uniform.add_id(buffer)
	var bindings := _device.uniform_set_create([uniform], kernel.shader, 0)
	if not bindings.is_valid() or not _device.uniform_set_is_valid(bindings):
		if bindings.is_valid():
			_device.free_rid(bindings)
		_device.free_rid(buffer)
		return {"error": "Could not bind the storage buffer at set 0, binding 0."}
	var commands := _device.compute_list_begin()
	if commands < 0:
		_device.free_rid(bindings)
		_device.free_rid(buffer)
		return {"error": "Could not begin the compute list."}
	_device.compute_list_bind_compute_pipeline(commands, kernel.pipeline)
	_device.compute_list_bind_uniform_set(commands, bindings, 0)
	_device.compute_list_dispatch(commands, groups.x, groups.y, groups.z)
	_device.compute_list_end()
	_device.submit()
	_device.sync()
	var output := _device.buffer_get_data(buffer)
	_device.free_rid(bindings)
	_device.free_rid(buffer)
	if output.size() != bytes.size():
		return {"error": "Unexpected compute readback size."}
	return {"error": "", "values": output.to_float32_array(), "cached": kernel.cached}


## Explicit desktop opt-in. The source and its imports must be real files
## visible to the subprocess. Never run this on player-supplied source.
func start_compile(source: String, entry: String) -> String:
	if _closed:
		return "Compute runtime is closed."
	if _worker != null:
		return "Finish the previous compile first."
	if OS.get_name() not in ["Windows", "macOS", "Linux", "FreeBSD", "NetBSD", "OpenBSD", "BSD"]:
		return "Runtime source compilation is desktop only."
	var compiler := OS.get_environment("FLEDGE_BIN")
	if not compiler.is_absolute_path() or compiler.contains("://") or not FileAccess.file_exists(compiler):
		return "Set FLEDGE_BIN to an absolute path to the trusted compiler executable."
	if OS.get_name() == "Windows" and compiler.get_extension().to_lower() != "exe":
		return "FLEDGE_BIN must point to an executable .exe file."
	var rooted := source.is_absolute_path() or source.begins_with("res://") or source.begins_with("user://")
	if not rooted or source.get_extension() != "fdg" or not entry.is_valid_identifier():
		return "Provide an absolute .fdg path and a compute entry name."
	var path := ProjectSettings.globalize_path(source)
	if not FileAccess.file_exists(path):
		return "Compiler source must exist outside the packed game archive."
	var token := "%d_%d_%d" % [OS.get_process_id(), get_instance_id(), Time.get_ticks_usec()]
	var temp := ProjectSettings.globalize_path("user://fledge_runtime_" + token)
	_worker = Thread.new()
	var result := _worker.start(_compile.bind(compiler, path, entry, temp))
	if result != OK:
		_worker = null
		return "Cannot start the compiler worker."
	return ""


static func _compile(compiler: String, source: String, entry: String, temp: String) -> Dictionary:
	if DirAccess.make_dir_absolute(temp) != OK:
		return {"error": "Cannot create a private compiler directory."}
	var output := temp.path_join("module.spv")
	var log_lines := []
	var code := OS.execute(compiler, [
		"shader", source, "--target", "spirv", "--entry", entry, "--entry-main", "-o", output
	], log_lines, true)
	var binary := PackedByteArray()
	if FileAccess.file_exists(output):
		if code == 0:
			binary = FileAccess.get_file_as_bytes(output)
		DirAccess.remove_absolute(output)
	DirAccess.remove_absolute(temp)
	if code != 0:
		return {"error": "Fledge exited with %d.\n%s" % [code, "\n".join(PackedStringArray(log_lines))]}
	if not Spirv.has_compute(binary, "main", true):
		return {"error": "The compiler did not produce one compute entry named main."}
	return {"error": "", "spirv": binary}


func compile_ready() -> bool:
	return _worker != null and not _worker.is_alive()


func finish_compile() -> Dictionary:
	if not compile_ready():
		return {"error": "No completed compilation is waiting."}
	var result: Variant = _worker.wait_to_finish()
	_worker = null
	if result is Dictionary:
		return result
	return {"error": "Compiler worker failed."}


## Retire one version after a successful reload. Finish all custom work
## that uses the borrowed RIDs first.
func release(binary: PackedByteArray) -> bool:
	for i in range(_kernels.size()):
		if _kernels[i].binary == binary:
			_free_kernel(_kernels[i])
			_kernels.remove_at(i)
			return true
	return false


func _free_kernel(kernel: Dictionary) -> void:
	_device.free_rid(kernel.pipeline)
	_device.free_rid(kernel.shader)


## Close may wait for an outstanding compiler process. All helper dispatches
## finish before returning. Finish any custom GPU work before calling close.
func close() -> void:
	if _closed:
		return
	_closed = true
	if _worker != null:
		_worker.wait_to_finish()
		_worker = null
	if _device != null:
		for kernel in _kernels:
			_free_kernel(kernel)
		_kernels.clear()
		_device.free()
		_device = null


func _notification(what: int) -> void:
	if what == NOTIFICATION_PREDELETE:
		close()
