# Logs 200,000 messages with a field to a file as JSON lines (Logger with a JSON formatter); prints the number of lines.
require "json"
require "logger"

path = ARGV[0] + "/json.log"
File.write(path, "")
log = Logger.new(path, level: Logger::INFO)
log.formatter = proc { |sev, time, _, msg| JSON.generate({time: time.utc.iso8601(3), level: sev.downcase, msg: msg[0], n: msg[1]}) + "\n" }
200000.times { |i| log.warn(['slow "request"', i.to_s]) }
log.close
puts File.foreach(path).count
