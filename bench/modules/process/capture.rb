# Runs `cat` on a 20 MB file 10 times and keeps its output (Open3); prints the total length.
require "open3"

puts (0...10).sum { Open3.capture3("cat", ARGV[0] + "/big.txt")[0].bytesize }
