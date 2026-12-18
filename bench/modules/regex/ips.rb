text = File.read(ARGV[0] + "/log.txt")
puts text.scan(/\b\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}\b/).size
