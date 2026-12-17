# Downloads a URL N times with Net::HTTP and prints the bytes. Usage: ruby download.rb URL N
require "net/http"
total = 0
ARGV[1].to_i.times { total += Net::HTTP.get(URI(ARGV[0])).bytesize }
puts total
