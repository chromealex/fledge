# Walks a tree of 20,000 files; prints their number and total size.
require "find"

n = total = 0
Find.find(ARGV[0] + "/tree") do |p|
  st = File.lstat(p)
  next unless st.file?
  n += 1
  total += st.size
end
puts "#{n} #{total}"
