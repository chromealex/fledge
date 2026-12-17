text = File.read(ARGV[0] + "/log.txt")
puts text.gsub(/\w+@example\.com/, "<email>").bytesize
