# NFC of 16 MB of decomposed text; prints the length in bytes.
puts File.read(ARGV[0] + "/nfd.txt", encoding: "UTF-8").unicode_normalize(:nfc).bytesize
