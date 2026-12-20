def fib(n)
  n < 2 ? n : fib(n - 1) + fib(n - 2)
end

def quick(a, lo, hi)
  i, j = lo, hi
  pivot = a[(lo + hi) / 2]
  while i <= j
    i += 1 while a[i] < pivot
    j -= 1 while a[j] > pivot
    if i <= j
      a[i], a[j] = a[j], a[i]
      i += 1
      j -= 1
    end
  end
  quick(a, lo, j) if lo < j
  quick(a, i, hi) if i < hi
end

n, rounds = ARGV[1].to_i, ARGV[2].to_i
case ARGV[0]
when 'iteration_pi_sum'
  last, total = 1.0, 0.0
  rounds.times do
    stop = n + last.to_i
    last = 0.0
    i = 1
    while i < stop
      k = i.to_f
      last += 1.0 / (k * k)
      i += 1
    end
    total += last
  end
  puts total
when 'recursion_fibonacci'
  last = total = 0
  rounds.times do
    last = fib(n + last % 5)
    total += last
  end
  puts total
else
  a = Array.new(n, 0.0)
  seed, digest = 17, 0
  rounds.times do
    n.times do |i|
      seed = seed * 48271 % 2147483647
      a[i] = seed / 2147483648.0
    end
    quick(a, 0, n - 1)
    n.times { |i| digest += (a[i] * 2147483648.0).to_i * (i + 1) }
    digest %= 2147483647
  end
  puts digest
end
