# Call overhead of C functions through Fiddle: `ruby calls.rb LIB add N` or `ruby calls.rb LIB text N`
require "fiddle/import"

module C
  extend Fiddle::Importer
  dlload ARGV[0]
  extern "long long add(long long, long long)"
  extern "long long text_len(const char *)"
end

n = ARGV[2].to_i
s = 0
if ARGV[1] == "add"
  n.times { |i| s = C.add(s, i) }
else
  t = "hello, fledge"
  n.times { s += C.text_len(t) }
end
puts s
