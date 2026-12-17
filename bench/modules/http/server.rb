# The benchmark server in Ruby: TCPServer and a thread per connection (the standard library; WEBrick is a gem now).
# Usage: ruby server.rb PORT
require "socket"
require "json"
require "uri"

server = TCPServer.new("0.0.0.0", ARGV[0].to_i)
loop do
  Thread.new(server.accept) do |c|
    begin
      while (line = c.gets)
        _method, target, _ = line.split(" ")
        nil while (h = c.gets) && h != "\r\n"
        u = URI.parse(target)
        if u.path == "/items"
          n = (URI.decode_www_form(u.query || "").to_h["n"] || "10").to_i
          body = JSON.generate((0...n).map { |i| { id: i, name: "item #{i}", price: i * 1.5, tags: ["a", "b"] } })
          kind = "application/json"
        else
          body, kind = "Hello, World!", "text/plain"
        end
        c.write("HTTP/1.1 200 OK\r\nContent-Type: #{kind}\r\nContent-Length: #{body.bytesize}\r\n\r\n#{body}")
      end
    rescue IOError, SystemCallError
    ensure
      c.close
    end
  end
end
