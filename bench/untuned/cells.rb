# See cells.fdg.
require "csv"
text = File.read(ARGV[0], encoding: "UTF-8")
rows = nil
fields = bytes = 0
ARGV[1].to_i.times do
  rows = CSV.parse(text)
  fields = rows.sum(&:size)
  bytes = rows.sum { |r| r.sum { |f| f ? f.bytesize : 0 } }
end
puts "#{rows.size} #{fields} #{bytes}"
