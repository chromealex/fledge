# Logs 200,000 messages with a field to a file (Logger; a quarter left out by the level); prints the number of lines.
require "logger"

path = ARGV[0] + "/text.log"
File.write(path, "")
log = Logger.new(path, level: Logger::INFO)
200000.times do |i|
  if i % 4 == 0
    log.debug("skipped #{i}")
  else
    log.info("request done n=#{i}")
  end
end
log.close
puts File.foreach(path).count
