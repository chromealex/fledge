# Writes a million lines of CSV into one text, then splits, changes and joins them.
csv = +""
x = 42
1_000_000.times do |i|
  x = (x * 1103515245 + 12345) % 2147483648
  csv << "#{i},item#{x % 5000},#{x / 5000 % 1000}\n"
end
puts csv.bytesize

total = 0
out = []
csv.strip.split("\n").each do |line|
  cells = line.split(",")
  price = cells[2].to_i
  if price >= 100
    total += price
    out << "#{cells[1].upcase}=#{cells[2]}"
  end
end
result = out.join(";")
puts total
puts result.bytesize
puts result[0, 60]
