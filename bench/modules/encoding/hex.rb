# Hex of 32 MB and back; prints the length of the text and whether the bytes came back.
data = File.binread(ARGV[0] + "/data.bin")
text = data.unpack1("H*")
back = [text].pack("H*")
puts text.bytesize
puts back == data
