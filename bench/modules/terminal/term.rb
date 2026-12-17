# terminal workloads in Ruby with ANSI codes in strings and gsub; see term.fdg.
CODE = /\e\[[0-?]*[ -\/]*[@-~]/
work, n = ARGV[0], ARGV[1].to_i
total = 0
n.times do |i|
  if work == "style"
    s = "\e[32m\e[1mitem #{i}\e[0m\e[0m \e[44m#{i}\e[0m"
    total += s.gsub(CODE, "").bytesize
  else
    part = n > 0 ? [i.fdiv(n), 1.0].min : 0.0
    full = (part * 40).to_i
    total += format("[%s%s] %3d%%", "=" * full, " " * (40 - full), (part * 100).to_i).bytesize
  end
end
puts total
