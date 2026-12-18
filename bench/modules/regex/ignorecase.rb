text = File.read(ARGV[0] + "/log.txt")
puts text.scan(/timeout|refused/i).size
