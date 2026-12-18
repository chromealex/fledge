# Parses 100,000 command lines against 8 options (OptionParser); prints a checksum of what it found.
require "optparse"

DEFAULTS = {verbose: false, force: false, dry_run: false, output: "out.txt", jobs: 4, level: "info"}.freeze
a = {}
parser = OptionParser.new do |o|
  o.banner = "Usage: tool [options] input [more...]"
  o.on("-v", "--verbose", "say more") { a[:verbose] = true }
  o.on("-f", "--force", "overwrite files") { a[:force] = true }
  o.on("-n", "--dry-run", "change nothing") { a[:dry_run] = true }
  o.on("-o", "--output FILE", "where to write") { |v| a[:output] = v }
  o.on("-j", "--jobs N", Integer, "jobs at once") { |v| a[:jobs] = v }
  o.on("-l", "--level LEVEL", "log level") { |v| a[:level] = v }
end
sum = 0
100000.times do |i|
  a.replace(DEFAULTS)
  words = ["-v", "--output", "o#{i % 10}.txt", "-j", (i % 8).to_s, "in.txt"]
  words += ["--force", "--level=debug", "extra.txt"] if i.even?
  rest = parser.parse(words)
  sum += a[:output].size + a[:jobs] + a[:level].size + rest.size + (a[:force] ? 1 : 0) + (a[:verbose] ? 1 : 0)
end
puts sum
