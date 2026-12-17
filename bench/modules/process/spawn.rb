# Runs `echo` 1,000 times and keeps what it writes (Open3); prints the total length.
require "open3"

puts (0...1000).sum { |i| Open3.capture3("echo", "run", i.to_s)[0].bytesize }
