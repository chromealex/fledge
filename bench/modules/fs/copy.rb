# Copies a tree of 20,000 files, counts the copies, and removes them.
require "fileutils"

to = ARGV[0] + "/copy"
FileUtils.cp_r(ARGV[0] + "/tree", to)
puts Dir.glob(to + "/**/*").count { |p| File.file?(p) }
FileUtils.rm_rf(to)
