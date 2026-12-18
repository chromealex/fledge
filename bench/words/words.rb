# Counts the words of a generated text and prints the most frequent ones.
def word(k)
  s = +""
  n = k
  loop do
    s << ("a".ord + n % 26).chr
    n /= 26
    return s if n == 0
  end
end

words = []
x = 42
3_000_000.times do
  x = (x * 1103515245 + 12345) % 2147483648
  words << word((x / 64 % 300) * (x / 65536 % 300))
end
text = words.join(" ")

counts = text.split(" ").tally
top = counts.keys.sort_by { |w| [-counts[w], w] }
puts top.size
top.first(10).each { |w| puts "#{w} #{counts[w]}" }
