# Declares 8 options and makes the --help text, 20,000 times (OptionParser); prints how many texts name --verbose.
require "optparse"

n = 0
20000.times do
  parser = OptionParser.new do |o|
    o.banner = "a tool with options\nUsage: tool [options] input [more...]"
    o.on("-v", "--verbose", "say more")
    o.on("-f", "--force", "overwrite files")
    o.on("-n", "--dry-run", "change nothing")
    o.on("-o", "--output FILE", "where to write (out.txt)")
    o.on("-j", "--jobs N", Integer, "jobs at once (4)")
    o.on("-l", "--level LEVEL", "log level (info)")
  end
  n += 1 if parser.help.include?("--verbose")
end
puts n
