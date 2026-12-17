# window workloads in Ruby on an array of RGBA bytes, with the same drawing rules as Fledge's; see draw.fdg.
W, H = 1280, 720
PX = Array.new(W * H * 4, 0)

def rect(x, y, rw, rh, c)
  x0, y0, x1, y1 = [x, 0].max, [y, 0].max, [x + rw, W].min, [y + rh, H].min
  return if x0 >= x1 || y0 >= y1
  q = [(c >> 16) & 255, (c >> 8) & 255, c & 255, 255] * (x1 - x0)
  (y0...y1).each { |r| PX[(r * W + x0) * 4, q.size] = q }
end

def line(x0, y0, x1, y1, c)
  dx, dy = (x1 - x0).abs, -(y1 - y0).abs
  sx, sy = x0 < x1 ? 1 : -1, y0 < y1 ? 1 : -1
  e = dx + dy
  q = [(c >> 16) & 255, (c >> 8) & 255, c & 255, 255]
  loop do
    PX[(y0 * W + x0) * 4, 4] = q if x0 >= 0 && y0 >= 0 && x0 < W && y0 < H
    break if x0 == x1 && y0 == y1
    e2 = 2 * e
    if e2 >= dy
      e += dy
      x0 += sx
    end
    if e2 <= dx
      e += dx
      y0 += sy
    end
  end
end

def circle(cx, cy, r, c)
  (-r..r).each do |dy|
    dx = 0
    dx += 1 while (dx + 1) * (dx + 1) + dy * dy <= r * r
    rect(cx - dx, cy + dy, 2 * dx + 1, 1, c) if cy + dy >= 0 && cy + dy < H
  end
end

def blit(src, sw, sh, x, y)
  sh.times do |sy|
    next if y + sy < 0 || y + sy >= H
    sw.times do |sx|
      next if x + sx < 0 || x + sx >= W
      s, d = (sy * sw + sx) * 4, ((y + sy) * W + x + sx) * 4
      a = src[s + 3]
      na = 255 - a
      if a == 255
        PX[d, 4] = src[s, 4]
      elsif a > 0
        3.times { |k| PX[d + k] = (src[s + k] * a + PX[d + k] * na + 127) / 255 }
        PX[d + 3] = a + (PX[d + 3] * na + 127) / 255
      end
    end
  end
end

work, frames = ARGV[0], ARGV[1].to_i
sprite = (0...32).flat_map { |y| (0...32).flat_map { |x| [x * 8, y * 8, 0x80, (x + y) * 4] } }
frames.times do |f|
  rect(0, 0, W, H, 0x102030)
  if work == "shapes"
    300.times { |i| rect((i * 37 + f * 3) % 1300 - 20, (i * 53 + f) % 740 - 20, 10 + i % 90, 8 + i % 60, i * 0x10101 + f) }
    100.times { |i| line((i * 13 + f) % 1280, (i * 7) % 720, (i * 29 + 400) % 1280, (i * 31 + f * 2) % 720, 0xFFFFFF - i) }
    50.times { |i| circle((i * 97 + f * 5) % 1280, (i * 61 + f) % 720, 5 + i % 30, 0x00FF00 + i * 3) }
  else
    400.times { |i| blit(sprite, 32, 32, (i * 41 + f * 7) % 1300 - 16, (i * 23 + f * 3) % 740 - 16) }
  end
end
puts PX.reduce(0) { |s, b| (s * 31 + b) & 0xFFFFFFFFFF }
