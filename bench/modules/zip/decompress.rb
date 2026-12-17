# Reads a gzip file of a 32 MB log and counts the requests with status 404.
require "zlib"
text = Zlib.gunzip(File.binread(ARGV[0] + "/log.txt.gz"))
puts text.bytesize
puts text.scan('" 404 ').size
