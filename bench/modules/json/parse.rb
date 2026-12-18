# Parses 10 MB of JSON into values; prints the number of users, the sum of their ages and the number of tags.
require "json"

users = JSON.parse(File.read(ARGV[0] + "/data.json", encoding: "UTF-8"))
puts "#{users.size} #{users.sum { |u| u["age"] }} #{users.sum { |u| u["tags"].size }}"
