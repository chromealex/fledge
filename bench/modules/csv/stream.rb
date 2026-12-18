require "csv"

rows = qty = 0
CSV.foreach(ARGV[0] + "/sales.csv", headers: true) do |r|
  rows += 1
  qty += r[4].to_i
end
puts "#{rows} #{qty}"
