# Reads a .env file of 200,000 variables by hand (no .env reader comes with Ruby); prints their number and the total length of the values.
env = {}
File.foreach(ARGV[0] + "/app.env", encoding: "UTF-8") do |line|
  line = line.strip
  next if line.empty? || line.start_with?("#")
  line = line[7..] if line.start_with?("export ")
  k, v = line.split("=", 2)
  v = v.strip
  v = v[1..-2] if v.size >= 2 && (v[0] == '"' || v[0] == "'") && v[-1] == v[0]
  env[k.strip] = v
end
puts "#{env.size} #{env.values.sum(&:bytesize)}"
