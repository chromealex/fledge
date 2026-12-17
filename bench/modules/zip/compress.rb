# gzip of a 32 MB log and back; prints the size and whether the text came back.
require "zlib"
text = File.binread(ARGV[0] + "/log.txt")
back = Zlib.gunzip(Zlib.gzip(text, level: 6))
puts back.bytesize
puts back == text ? "true" : "false"
