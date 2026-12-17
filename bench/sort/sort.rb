# Sorts a million people by score, then by name.
Person = Struct.new(:id, :score, :name)

def check(people)
  people.reduce(0) { |h, p| (h * 31 + p.id) % 1000000007 }
end

people = []
x = 42
1_000_000.times do |i|
  x = (x * 1103515245 + 12345) % 2147483648
  people << Person.new(i, x / 1024 % 100000, "user#{x % 900000}")
end
# sort_by is not stable; the index keeps equal keys in order
people = people.sort_by.with_index { |p, i| [-p.score, i] }
puts check(people)
people = people.sort_by.with_index { |p, i| [p.name, i] }
puts check(people)
