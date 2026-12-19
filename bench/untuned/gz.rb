# See gz.fdg.
require "zlib"
mode, path, n = ARGV
data = File.binread(path)
if mode == "save"
  File.binwrite(n, Zlib.gzip(data, level: 6))
else
  out = nil
  n.to_i.times { out = mode == "pack" ? Zlib.gzip(data, level: 6) : Zlib.gunzip(data) }
  puts out.bytesize
end
