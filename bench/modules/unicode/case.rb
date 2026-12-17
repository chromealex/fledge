# Upper and lower case of 16 MB of text in nine scripts; prints the lengths in bytes.
text = File.read(ARGV[0] + "/text.txt", encoding: "UTF-8")
puts text.upcase.bytesize, text.downcase.bytesize
