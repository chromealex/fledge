# Builds and walks many binary trees (the "binary trees" benchmark).
Tree = Struct.new(:kids)

def build(depth)
  return Tree.new([]) if depth == 0

  Tree.new([build(depth - 1), build(depth - 1)])
end

def size(t)
  return 1 if t.kids.empty?

  1 + size(t.kids[0]) + size(t.kids[1])
end

top = 16
long_lived = build(top)
4.step(top, 4) do |depth|
  rounds = 1 << (top - depth + 4)
  total = 0
  rounds.times { total += size(build(depth)) }
  puts "#{rounds} trees of depth #{depth}: #{total}"
end
puts size(long_lived)
