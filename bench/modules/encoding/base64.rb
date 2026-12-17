# Base64 of 32 MB and back; prints the length of the text and whether the bytes came back.
data = File.binread(ARGV[0] + "/data.bin")
text = [data].pack("m0")
back = text.unpack1("m0")
puts text.bytesize
puts back == data
