@tool
extends RefCounted


# Check the instruction boundaries and OpEntryPoint records of trusted modules.
# A Godot runtime module needs one GLCompute entry named main.
static func has_compute(binary: PackedByteArray, entry: String, single: bool = false) -> bool:
	if binary.size() < 20 or binary.size() % 4 != 0 or binary.decode_u32(0) != 0x07230203:
		return false
	if binary.decode_u32(12) == 0 or binary.decode_u32(16) != 0:
		return false
	var offset := 20
	var found := false
	var count := 0
	while offset < binary.size():
		var op := binary.decode_u32(offset)
		var end := offset + (op >> 16) * 4
		if end <= offset or end > binary.size():
			return false
		if (op & 0xffff) == 15:
			count += 1
			if end - offset < 16:
				return false
			var start := offset + 12
			var stop := start
			while stop < end and binary[stop] != 0:
				stop += 1
			if stop == end:
				return false
			if binary.decode_u32(offset + 4) == 5:
				if binary.slice(start, stop).get_string_from_ascii() == entry:
					found = true
		offset = end
	return found and (not single or count == 1)
