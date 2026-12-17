require "csv"

cities = ["Oslo", "Riga", "Lisbon", "Kyoto", "Austin"]
notes = ["", "paid", "cash, card", 'said "later"', "two\nlines"]
text = CSV.generate(row_sep: "\n", quote_empty: false) do |csv|
  csv << ["id", "city", "amount", "note"]
  1_000_000.times { |i| csv << [i, cities[i % 5], "#{i % 5000}.#{i % 100}", notes[i % 5]] }
end
puts text.bytesize
