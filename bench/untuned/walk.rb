# See walk.fdg.
require "json"

def walk(v, n)
  case v
  when Hash
    n[0] += 1
    v.each { |k, x| n[6] += k.bytesize; walk(x, n) }
  when Array
    n[1] += 1
    v.each { |x| walk(x, n) }
  when String
    n[2] += 1
    n[6] += v.bytesize
  when Numeric then n[3] += 1
  when nil then n[5] += 1
  else n[4] += 1
  end
end

text = File.read(ARGV[0], encoding: "UTF-8")
n = nil
ARGV[1].to_i.times { walk(JSON.parse(text, max_nesting: 600), n = [0] * 7) }
puts n.join(" ")
