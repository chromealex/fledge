# Reads 10 MB of JSON into structs and writes them back as compact JSON; prints its size in bytes.
require "json"

Address = Struct.new(:city, :zip, :line, keyword_init: true)
User = Struct.new(:id, :name, :email, :age, :score, :active, :tags, :address, :note, keyword_init: true)

users = JSON.parse(File.read(ARGV[0] + "/data.json", encoding: "UTF-8"), symbolize_names: true).map do |d|
  d[:address] = Address.new(**d[:address])
  User.new(**d)
end
puts JSON.generate(users.map { |u| u.to_h.merge(address: u.address.to_h) }).bytesize
