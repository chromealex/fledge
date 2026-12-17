# Parses a million times with offsets; prints the sum of their seconds.
require "time"
sum = 0
File.foreach(ARGV[0] + "/times.txt") { |line| sum += Time.strptime(line.chomp, "%Y-%m-%dT%H:%M:%S%z").to_i }
puts sum
