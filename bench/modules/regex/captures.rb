text = File.read(ARGV[0] + "/log.txt")
took = text.scan(/status=5\d\d took=(\d+)ms/).map { |(t)| t.to_i }
puts "#{took.size} #{took.sum}"
