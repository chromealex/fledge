# vector workloads in Ruby with a small Vec3 struct and 4x4 arrays; see vec.fdg.
V3 = Struct.new(:x, :y, :z) do
  def +(b) = V3.new(x + b.x, y + b.y, z + b.z)
  def -(b) = V3.new(x - b.x, y - b.y, z - b.z)
  def scale(s) = V3.new(x * s, y * s, z * s)
  def dot(b) = x * b.x + y * b.y + z * b.z
  def cross(b) = V3.new(y * b.z - z * b.y, z * b.x - x * b.z, x * b.y - y * b.x)
  def normalize
    l = Math.sqrt(dot(self))
    l == 0 ? self : scale(1.0 / l)
  end
end

def matmul(a, b)
  r = Array.new(16)
  4.times { |c| 4.times { |k| r[c * 4 + k] = a[k] * b[c * 4] + a[4 + k] * b[c * 4 + 1] + a[8 + k] * b[c * 4 + 2] + a[12 + k] * b[c * 4 + 3] } }
  r
end

def rotation(x, y, z, w)
  x2, y2, z2 = x + x, y + y, z + z
  xx, xy, xz, yy, yz, zz = x * x2, x * y2, x * z2, y * y2, y * z2, z * z2
  wx, wy, wz = w * x2, w * y2, w * z2
  [1 - (yy + zz), xy + wz, xz - wy, 0, xy - wz, 1 - (xx + zz), yz + wx, 0, xz + wy, yz - wx, 1 - (xx + yy), 0, 0, 0, 0, 1]
end

def look_at(eye, target, up)
  f = (target - eye).normalize
  s = f.cross(up).normalize
  u = s.cross(f)
  [s.x, u.x, -f.x, 0, s.y, u.y, -f.y, 0, s.z, u.z, -f.z, 0, -s.dot(eye), -u.dot(eye), f.dot(eye), 1]
end

def particles(n, steps)
  pos = Array.new(n) { |i| V3.new(i * 0.001, 1.0 + i * 0.0001, -i * 0.002) }
  vel = Array.new(n) { |i| V3.new(1.0, i * 0.0003, 0.5) }
  g, dt = V3.new(0.0, -9.81, 0.0), 0.001
  steps.times do
    n.times do |i|
      v = vel[i] + g.scale(dt)
      v -= v.normalize.scale(0.01 * dt * v.dot(v))
      p = pos[i] + v.scale(dt)
      if p.y < 0
        p = V3.new(p.x, -p.y, p.z)
        v = V3.new(v.x, -v.y * 0.9, v.z)
      end
      vel[i] = v
      pos[i] = p
    end
  end
  s = pos.reduce(V3.new(0.0, 0.0, 0.0)) { |a, p| a + p }
  puts "#{(s.x * 1000.0).to_i} #{(s.y * 1000.0).to_i} #{(s.z * 1000.0).to_i}"
end

def transform(n, frames)
  pts = Array.new(n) { |i| V3.new(i * 0.0001 - 5.0, (i % 100) * 0.1 - 5.0, (i % 37) * 0.2 - 3.0) }
  axis = V3.new(0.3, 1.0, 0.2).normalize
  t0, r0 = 1.0 / Math.tan(0.5), 1.0 / (0.1 - 100.0)
  proj = [t0 / (16.0 / 9.0), 0, 0, 0, 0, t0, 0, 0, 0, 0, (0.1 + 100.0) * r0, -1, 0, 0, 2.0 * 0.1 * 100.0 * r0, 0]
  acc = 0.0
  frames.times do |fr|
    t = fr * 0.01
    s = Math.sin(t * 0.5)
    model = matmul([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0.0, 0.0, -10.0 - t, 1], rotation(axis.x * s, axis.y * s, axis.z * s, Math.cos(t * 0.5)))
    a = matmul(proj, matmul(look_at(V3.new(t, 2.0, 5.0), V3.new(0.0, 0.0, -10.0), V3.new(0.0, 1.0, 0.0)), model))
    pts.each do |p|
      x = a[0] * p.x + a[4] * p.y + a[8] * p.z + a[12]
      y = a[1] * p.x + a[5] * p.y + a[9] * p.z + a[13]
      z = a[2] * p.x + a[6] * p.y + a[10] * p.z + a[14]
      w = a[3] * p.x + a[7] * p.y + a[11] * p.z + a[15]
      x, y, z = x / w, y / w, z / w if w != 1.0 && w != 0.0
      acc += x + y + z
    end
  end
  puts (acc * 1000.0).to_i
end

work, n, k = ARGV[0], ARGV[1].to_i, ARGV[2].to_i
work == "particles" ? particles(n, k) : transform(n, k)
