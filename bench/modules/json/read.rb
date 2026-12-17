# Reads 10 MB of JSON into structs; prints the number of users, the sum of their ages and the number of tags.
require "json"

Address = Struct.new(:city, :zip, :line, keyword_init: true)
User = Struct.new(:id, :name, :email, :age, :score, :active, :tags, :address, :note, keyword_init: true)

users = JSON.parse(File.read(ARGV[0] + "/data.json", encoding: "UTF-8"), symbolize_names: true).map do |d|
  d[:address] = Address.new(**d[:address])
  User.new(**d)
end
puts "#{users.size} #{users.sum(&:age)} #{users.sum { |u| u.tags.size }}"
