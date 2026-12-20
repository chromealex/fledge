@tool
extends EditorPlugin

const Builder = preload("builder.gd")
const MENU := "Build Fledge Compute Shader…"

var dialog: ConfirmationDialog
var picker: FileDialog
var source: LineEdit
var entry: LineEdit
var status: TextEdit


func _enter_tree() -> void:
	dialog = ConfirmationDialog.new()
	dialog.title = "Fledge Compute Shader"
	dialog.ok_button_text = "Build"
	dialog.dialog_hide_on_ok = false
	dialog.confirmed.connect(_build_shader)
	get_editor_interface().get_base_control().add_child(dialog)

	var content := VBoxContainer.new()
	dialog.add_child(content)
	var row := HBoxContainer.new()
	content.add_child(row)
	source = LineEdit.new()
	source.placeholder_text = "res://shaders/scale.fdg"
	source.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(source)
	var browse := Button.new()
	browse.text = "Browse…"
	browse.pressed.connect(_browse)
	row.add_child(browse)
	entry = LineEdit.new()
	entry.placeholder_text = "Compute entry"
	entry.text = "scale"
	content.add_child(entry)
	status = TextEdit.new()
	status.editable = false
	status.custom_minimum_size = Vector2(560, 140)
	status.wrap_mode = TextEdit.LINE_WRAPPING_BOUNDARY
	status.text = "Select a .fdg file and enter its compute function name."
	content.add_child(status)

	picker = FileDialog.new()
	picker.access = FileDialog.ACCESS_RESOURCES
	picker.file_mode = FileDialog.FILE_MODE_OPEN_FILE
	picker.add_filter("*.fdg", "Fledge source")
	picker.file_selected.connect(_selected)
	dialog.add_child(picker)
	add_tool_menu_item(MENU, _show_dialog)


func _exit_tree() -> void:
	remove_tool_menu_item(MENU)
	dialog.queue_free()


func _show_dialog() -> void:
	dialog.popup_centered()


func _browse() -> void:
	picker.popup_centered_ratio(0.7)


func _selected(path: String) -> void:
	source.text = path
	status.text = "Build writes a generated .glsl beside the source."


func _build_shader() -> void:
	var path := source.text.strip_edges()
	var name_text := entry.text.strip_edges()
	var error := Builder.build(path, name_text)
	if not error.is_empty():
		status.text = error
		return
	status.text = "Built " + Builder.output_path(path, name_text)
	get_editor_interface().get_resource_filesystem().scan()
