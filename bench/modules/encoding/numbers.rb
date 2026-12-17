# Writes 4 million u32 (little endian) and f64 (big endian) numbers as bytes, then reads them back.
n = 4_000_000
data = String.new(capacity: n * 12, encoding: Encoding::BINARY)
n.times { |i| data << [(i * 2654435761) & 0xFFFFFFFF, i * 0.5].pack("L<G") }
ints = 0
floats = 0.0
n.times do |k|
  a, b = data.unpack("L<G", offset: k * 12)
  ints += a
  floats += b
end
puts data.bytesize, ints, floats.to_i
