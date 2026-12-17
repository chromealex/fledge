# audio workloads in Ruby with plain arrays of floats (doubles, not f32); see snd.fdg.
RATE = 44100

def tone(freq, shape)
  step = freq / RATE.to_f
  ph = 0.0
  Array.new(RATE) do
    v = case shape
        when 1 then ph < 0.5 ? 1.0 : -1.0
        when 2 then 2 * ph - 1
        when 3 then ph < 0.5 ? 4 * ph - 1 : 3 - 4 * ph
        else Math.sin(2 * Math::PI * ph)
        end
    ph += step
    ph -= ph.floor
    v
  end
end

def total(s) = (s.sum(0.0) * 1000.0).to_i

work, n = ARGV[0], ARGV[1].to_i
if work == "tones"
  puts (0...n).sum { |i| total(tone(100 + (i % 50) * 10, i % 4)) }
else
  parts = Array.new(8) { |i| tone(220 + i * 55, i % 4) }
  frames = RATE * 60
  track = Array.new(frames * 2, 0.0)
  n.times do |i|
    at = (((i % 59) + (i % 7) * 0.1) * RATE + 0.5).floor
    src = parts[i % 8]
    [RATE, frames - at].min.times do |f|
      v = src[f] * 0.01
      track[(at + f) * 2] += v
      track[(at + f) * 2 + 1] += v
    end
  end
  track.map! { |x| x * 0.5 }
  puts total(track)
end
