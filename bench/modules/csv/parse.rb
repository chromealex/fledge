require "csv"

rows = CSV.read(ARGV[0] + "/sales.csv")
puts "#{rows.size} #{rows.count { |r| r[6] && !r[6].empty? }}"
